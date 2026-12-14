"""The app's input rules in Pydantic (ADR 0028 section 4), for FastAPI and Ninja: a subclass of a part's generated model
whose validators raise `PydanticCustomError(name, ...)`. The copy of a part is `model_dump(exclude_unset=True)` in
Python mode, validated strictly as the app's model, so an absent member stays absent; a Pydantic location is read back
to the wire's JSON pointer, and an app's own member points at its nearest mapped parent."""

import inspect
import logging
from collections.abc import Awaitable, Callable, Mapping, Sequence
from typing import Final

import pydantic

from seampact.codegen.runtime.contract import HEADER_PART, PATH_PART, QUERY_PART, ApiContract
from seampact.codegen.runtime.failures import BoundaryFailureError
from seampact.codegen.runtime.input_decoding import Issue
from seampact.codegen.runtime.input_rules import (
    RULE_PARTS,
    InputRuleSets,
    PartCheck,
    RuleNameLog,
    input_rule_problems,
    refuse_by_rules,
)
from seampact.codegen.runtime.ir_view import ir_map
from seampact.codegen.runtime.pydantic.contract_input import InputBuilder
from seampact.codegen.runtime.pydantic.issues import mapped_body_pointer, part_pointer

type InputRules = InputRuleSets[type[pydantic.BaseModel]]
"""What `bind_<api>(input_rules=...)` takes: `{"<operationId>": {"<part>": Model}}`, each model a subclass of the part's
generated model (`<Op>Path`, `<Op>Query`, `<Op>Headers`, or the body's schema model)."""

_INPUT_FIELD: Final = "input"
_BODY_PART: Final = "body"
_WIRE_PART: Final = {"path": PATH_PART, "query": QUERY_PART, "headers": HEADER_PART, _BODY_PART: _BODY_PART}
# Pydantic's own errors for a bare `ValueError` or `assert`, which name no rule.
_UNNAMED: Final = frozenset({"value_error", "assertion_error"})


class PydanticPartCheck:
    """The rules of one part: the app's model, and how a location of its errors reads back to a wire pointer."""

    def __init__(
        self,
        operation_id: str,
        part: str,
        model: type[pydantic.BaseModel],
        pointer: Callable[[Sequence[int | str]], str],
        names: RuleNameLog,
    ) -> None:
        self._operation_id = operation_id
        self._part = part
        self._model = model
        self._pointer = pointer
        self._names = names

    def issues(self, value: object) -> list[Issue]:
        if not isinstance(value, pydantic.BaseModel):
            raise BoundaryFailureError(
                f"seampact: the {self._part} part of operation '{self._operation_id}' is a {type(value).__qualname__}, "
                "not a Pydantic model, so its input rules cannot run; remove the rules or regenerate the api."
            )

        try:
            self._model.model_validate(value.model_dump(exclude_unset=True), strict=True)
        except pydantic.ValidationError as error:
            return [
                Issue(
                    _WIRE_PART[self._part],
                    self._pointer(detail["loc"]),
                    self._names.rendered(self._operation_id, self._part, detail["type"], _UNNAMED),
                )
                for detail in error.errors()
            ]

        return []


class PydanticOperationRules:
    """The app's rules of one operation, built once when its route is added."""

    def __init__(
        self,
        contract: ApiContract,
        operation_id: str,
        builder: InputBuilder,
        rules: Mapping[str, type[pydantic.BaseModel]],
        names: RuleNameLog,
    ) -> None:
        self._contract = contract
        self._operation_id = operation_id
        self._checks: dict[str, PartCheck] = {
            part: PydanticPartCheck(operation_id, part, model, _pointer_of(contract, operation_id, part), names)
            for part, model in rules.items()
            if part in builder.part_models() and isinstance(model, type) and issubclass(model, pydantic.BaseModel)
        }

    async def refuse(self, typed: object, abandon: Callable[[], Awaitable[object]]) -> None:
        """Raises the operation's `schemaInvalid` refusal when a rule refuses a part of the typed request, after
        `abandon` released the idempotency claim."""
        await refuse_by_rules(self._contract, self._operation_id, self._checks, _request_parts(typed), abandon)


def operation_rules(
    contract: ApiContract,
    operation_id: str,
    builder: InputBuilder,
    rule_sets: InputRules,
    logger: logging.Logger,
) -> PydanticOperationRules | None:
    """The rules registered for `operation_id`, None when the app registered none; a registration the boot check
    refuses (a part without input, a value that is no model) is left out here."""
    rules = rule_sets.get(operation_id)

    return None if not rules else PydanticOperationRules(contract, operation_id, builder, rules, RuleNameLog(logger))


def pydantic_rule_problems(
    contract: ApiContract,
    kept: Mapping[str, object],
    builders: Mapping[str, InputBuilder],
    rule_sets: InputRules,
    bind_name: str,
) -> list[str]:
    """The boot problems of the registered models: those every runtime shares, a part without input, a value that
    is no model class, a model that does not extend its generated part model, and an async validator."""

    def problem_of(operation_id: str, part: str, rules: object) -> str | None:
        builder = builders.get(operation_id)
        generated = None if builder is None else builder.part_models().get(part)

        if generated is None:
            return f"the operation has no '{part}' input that is a model, so no rule can extend it; remove the rules"

        if not isinstance(rules, type) or not issubclass(rules, pydantic.BaseModel):
            return (
                f"the '{part}' rules are {rules!r}, not a Pydantic model class; pass a subclass of {generated.__name__}"
            )

        if not issubclass(rules, generated):
            return f"the model {rules.__name__} of '{part}' does not extend {generated.__name__}; subclass it"

        return _async_validator_problem(rules, part)

    return input_rule_problems(contract, kept, rule_sets, problem_of, bind_name)


def _async_validator_problem(model: type[pydantic.BaseModel], part: str) -> str | None:
    decorators = model.__pydantic_decorators__
    asynchronous = [
        item.cls_var_name for item in decorators.field_validators.values() if inspect.iscoroutinefunction(item.func)
    ] + [item.cls_var_name for item in decorators.model_validators.values() if inspect.iscoroutinefunction(item.func)]

    if not asynchronous:
        return None

    return (
        f"the model {model.__name__} of '{part}' has the async validators {', '.join(asynchronous)}, and Pydantic "
        "rules run synchronously; make them plain functions, and keep an async read in the handler"
    )


def _pointer_of(contract: ApiContract, operation_id: str, part: str) -> Callable[[Sequence[int | str]], str]:
    if part == _BODY_PART:
        type_use = ir_map(ir_map(contract.operation(operation_id), "input"), "schema")

        return lambda location: mapped_body_pointer(contract, type_use, location)

    wire_part = _WIRE_PART[part]
    members = contract.part_members(operation_id, wire_part)
    attributes = set(members.values())

    def pointer(location: Sequence[int | str]) -> str:
        # A model-level error, or a member the contract does not name, points at the part's root.
        return part_pointer(wire_part, members, location) if location and location[0] in attributes else ""

    return pointer


def _request_parts(typed: object) -> dict[str, object]:
    """The parts of the typed request's input the handler receives, by registration name."""
    input_ = getattr(typed, _INPUT_FIELD, None)

    return {part: value for part in RULE_PARTS if (value := getattr(input_, part, None)) is not None}
