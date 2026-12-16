"""The app's input rules on DRF (ADR 0028 section 4): `settings.SEAMPACT["<api>"]["input_rules"]` maps an operation id,
then an input part (`path`, `query`, `headers`, `body`), to the dotted path of a serializer class, a subclass of the
generated one or the app's own, whose `validate()` and `validate_<field>()` raise `ValidationError(..., code=name)`.
The copy a rule sees is the part's validated data, run as the serializer's input; an error key reads back to the wire's
JSON pointer, and a key the contract does not name (`non_field_errors`) points at its nearest mapped parent."""

import copy
import inspect
import logging
from collections.abc import Callable, Mapping
from functools import cache
from typing import Final

from rest_framework import serializers

from seampact.codegen.runtime.contract import ApiContract
from seampact.codegen.runtime.input_decoding import Issue
from seampact.codegen.runtime.input_rules import (
    BODY_PART,
    RULE_PARTS,
    WIRE_PART,
    PartCheck,
    RuleNameLog,
    input_rule_problems,
    refuse_by_rules,
)
from seampact.codegen.runtime.ir_view import IrMap, ir_map, ir_string
from seampact.codegen.runtime.sync_driver import run_without_suspension
from seampact.django.runtime.api_settings import SETTINGS_NAME, SettingsError, api_settings
from seampact.drf.runtime.access_classes import imported_class
from seampact.drf.runtime.typed_input import serializer_issues

INPUT_RULES_KEY: Final = "input_rules"
# DRF's code for an error raised without one: it names no rule.
_UNNAMED: Final = frozenset({"invalid"})
_REF_KIND: Final = "ref"

type RuleClass = type[serializers.Serializer[object]]


class SerializerPartCheck:
    """The rules of one part: the app's serializer, run on a copy of the part's validated data."""

    def __init__(
        self, contract: ApiContract, operation_id: str, part: str, rules: RuleClass, names: RuleNameLog
    ) -> None:
        self._contract = contract
        self._operation_id = operation_id
        self._part = part
        self._rules = rules
        self._names = names

    def issues(self, value: object) -> list[Issue]:
        serializer = self._rules(data=copy.deepcopy(value))

        if serializer.is_valid():
            return []

        def rule_name(code: str, _type_use: IrMap) -> str:
            return self._names.rendered(self._operation_id, self._part, code, _UNNAMED)

        return serializer_issues(self._contract, self._operation_id, {self._part: serializer.errors}, rule_name)


def refuse_by_input_rules(
    contract: ApiContract, operation_id: str, validated: Mapping[str, object], abandon: Callable[[], object]
) -> None:
    """Raises the operation's `schemaInvalid` refusal when a rule of the app refuses a part of the validated input,
    after `abandon` released the idempotency claim; does nothing for an operation without rules."""
    checks = _checks(contract, operation_id)

    if not checks:
        return

    async def abandoning() -> None:
        abandon()

    run_without_suspension(refuse_by_rules(contract, operation_id, checks, validated, abandoning))


def input_rules_problems(contract: ApiContract, own: Mapping[str, object]) -> list[str]:
    """Every problem of the api's `input_rules` setting, each by operation and part with the fix."""
    if INPUT_RULES_KEY not in own:
        return []

    try:
        registered = _registered(contract.api, own)
    except SettingsError as refused:
        return [str(refused)]

    kept = dict.fromkeys(contract.operation_ids())

    def problem_of(operation_id: str, part: str, path: object) -> str | None:
        return _registration_problem(contract, operation_id, part, path)

    return input_rule_problems(contract, kept, registered, problem_of, _setting(contract.api))


def _registration_problem(contract: ApiContract, operation_id: str, part: str, path: object) -> str | None:
    if not _has_input(contract, operation_id, part):
        return f"the operation has no '{part}' input an object serializer can check; remove the rules"

    try:
        rules = _rule_class(contract.api, operation_id, part, path)
    except SettingsError as refused:
        return str(refused)

    asynchronous = [
        name
        for name in dir(rules)
        if (name == "validate" or name.startswith("validate_")) and inspect.iscoroutinefunction(getattr(rules, name))
    ]

    if asynchronous:
        return (
            f"the serializer {rules.__name__} of '{part}' has the async methods {', '.join(asynchronous)}, and DRF "
            "rules run synchronously; make them plain methods, and keep an async read in the handler"
        )

    return None


def _has_input(contract: ApiContract, operation_id: str, part: str) -> bool:
    if part != BODY_PART:
        return part in WIRE_PART and bool(contract.part_members(operation_id, WIRE_PART[part]))

    type_use = ir_map(ir_map(contract.operation(operation_id), "input"), "schema")

    return ir_string(type_use, "kind") == _REF_KIND


def _checks(contract: ApiContract, operation_id: str) -> dict[str, PartCheck]:
    registered = _registered(contract.api, api_settings(contract.api)).get(operation_id, {})
    names = _rule_names(contract.api)

    return {
        part: SerializerPartCheck(
            contract, operation_id, part, _rule_class(contract.api, operation_id, part, registered[part]), names
        )
        for part in RULE_PARTS
        if part in registered
    }


def _rule_class(api: str, operation_id: str, part: str, path: object) -> RuleClass:
    """The serializer class `path` names; raises `SettingsError` for a value that is no dotted path to one."""
    where = f"{_setting(api)}['{operation_id}']['{part}']"

    if not isinstance(path, str):
        raise SettingsError(
            f"{where} is {path!r}, not a dotted path; name one serializer, and combine several by inheritance."
        )

    return imported_class(where, path, serializers.Serializer)


def _registered(api: str, own: Mapping[str, object]) -> Mapping[str, Mapping[str, object]]:
    """The registration of `own`, an operation id to its parts; raises `SettingsError` when it has another shape."""
    registered = own.get(INPUT_RULES_KEY, {})
    setting = _setting(api)

    if not isinstance(registered, Mapping):
        raise SettingsError(f"{setting} is a {type(registered).__name__}; set a dict keyed by operation id.")

    for operation_id, parts in registered.items():
        if not isinstance(parts, Mapping):
            raise SettingsError(
                f"{setting}['{operation_id}'] is a {type(parts).__name__}; set a dict keyed by input part."
            )

    return registered


@cache
def _rule_names(api: str) -> RuleNameLog:
    return RuleNameLog(logging.getLogger(f"seampact.{api}"))


def _setting(api: str) -> str:
    return f"settings.{SETTINGS_NAME}['{api}']['{INPUT_RULES_KEY}']"
