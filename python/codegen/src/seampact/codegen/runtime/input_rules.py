"""Step 8b of the check order (ADR 0028): the app's own input rules, run after the idempotency claim, on a copy of each
part the handler receives. A rule can only refuse: its issues are answered together as the operation's `schemaInvalid`
refusal, rendered `app.<name>` and capped like the contract's issues, and the claim is released first so a corrected
retry with the same key is checked again. Pydantic (FastAPI, Ninja) and DRF share this step and give it their checks."""

import logging
import re
from collections.abc import Awaitable, Callable, Mapping
from typing import Final, Protocol

from seampact.codegen.runtime.contract import HEADER_PART, PATH_PART, QUERY_PART, ApiContract
from seampact.codegen.runtime.failures import BoundaryFailureError
from seampact.codegen.runtime.input_decoding import Issue, schema_invalid

MAX_RENDERED_ISSUES: Final = 100
RULE_PARTS: Final = ("path", "query", "headers", "body")
BODY_PART: Final = "body"
# The contract's name of each part an app registers rules on; the contract calls the headers `header`.
WIRE_PART: Final = {"path": PATH_PART, "query": QUERY_PART, "headers": HEADER_PART, BODY_PART: BODY_PART}
APP_RULE_PREFIX: Final = "app."
INVALID_RULE: Final = "app.invalid"
_NAME: Final = re.compile(r"[A-Za-z][A-Za-z0-9_.-]{0,63}")
_UUID_SHAPED: Final = re.compile(r"[0-9a-fA-F]{8}-[0-9a-fA-F]{4}-[0-9a-fA-F]{4}-[0-9a-fA-F]{4}-[0-9a-fA-F]{12}")

type InputRuleSets[Rules] = Mapping[str, Mapping[str, Rules]]
"""What an app registers: its rules by operation id, then by input part (`path`, `query`, `headers`, `body`)."""


class PartCheck(Protocol):
    """The app's rules on one part of one operation."""

    def issues(self, value: object) -> list[Issue]:
        """The issues of the rules on `value`, the part as the handler receives it; the rules never change it."""
        ...


class RuleNameLog:
    """Renders the name an app rule reports, and logs the fix once per rule that has no usable name."""

    def __init__(self, logger: logging.Logger) -> None:
        self._logger = logger
        self._logged: set[tuple[str, str, str]] = set()

    def rendered(self, operation_id: str, part: str, reported: str, unnamed: frozenset[str] = frozenset()) -> str:
        """`app.<reported>` for a name that matches `[A-Za-z][A-Za-z0-9_.-]{0,63}` and is no UUID, else `app.invalid`.
        A name in `unnamed` is the library's own default (Pydantic's `value_error`), which names no rule."""
        if reported not in unnamed and _NAME.fullmatch(reported) and not _UUID_SHAPED.fullmatch(reported):
            return APP_RULE_PREFIX + reported

        key = (operation_id, part, reported)

        if key not in self._logged:
            self._logged.add(key)
            self._logger.warning(
                "seampact: an input rule of operation '%s' on its %s part reports no usable name (%r), so its issue is "
                "'%s'; give the rule a name made of letters, digits, '_', '.' or '-', starting with a letter, at most "
                "64 characters and not shaped like a UUID.",
                operation_id,
                part,
                reported,
                INVALID_RULE,
            )

        return INVALID_RULE


async def refuse_by_rules(
    contract: ApiContract,
    operation_id: str,
    checks: Mapping[str, PartCheck],
    parts: Mapping[str, object],
    abandon: Callable[[], Awaitable[object]],
) -> None:
    """Runs each part's check in the order path, query, headers, body. With any issue, releases the claim through
    `abandon` and raises the operation's `schemaInvalid` refusal with every issue, at most `MAX_RENDERED_ISSUES`.

    Raises `BoundaryFailureError` for a rule that raised: its message never reaches the reply."""
    issues: list[Issue] = []

    for part in RULE_PARTS:
        check = checks.get(part)

        if check is None or part not in parts:
            continue

        try:
            issues += check.issues(parts[part])
        except BoundaryFailureError:
            raise
        except Exception as error:
            raise BoundaryFailureError(
                f"seampact: an input rule of operation '{operation_id}' raised {type(error).__qualname__} on its "
                f"{part} part; a rule refuses by reporting an issue, so fix the code that raises."
            ) from error

    if issues:
        await abandon()

        raise schema_invalid(contract, operation_id, issues[:MAX_RENDERED_ISSUES])


def input_rule_problems(
    contract: ApiContract,
    kept: Mapping[str, object],
    rule_sets: InputRuleSets[object],
    problem_of: Callable[[str, str, object], str | None],
    registration: str,
) -> list[str]:
    """The boot problems of the registered rules: an operation the api does not keep (misspelt, or left out by the
    entry's `operations` filter), a relay operation, and what `problem_of(operation_id, part, rules)` finds in one
    registration (a part without input, a model that does not extend its generated part model). `registration` names
    where the app registered the rules, as the problems quote it."""
    problems: list[str] = []

    for operation_id, parts in rule_sets.items():
        where = f"{registration} for operation '{operation_id}'"

        if operation_id not in kept:
            problems.append(
                f"{where}: the api keeps no such operation; correct the operation id, or remove it if the entry's "
                "`operations` filter drops the operation"
            )
            continue

        relayed = contract.operation(operation_id).get("relays")

        if relayed:
            problems.append(
                f"{where}: the operation relays another api's operation, which runs its own rules; register them "
                "on the public operation"
            )
            continue

        for part, rules in parts.items():
            problem = f"part '{part}' is none of {', '.join(RULE_PARTS)}" if part not in RULE_PARTS else None
            problem = problem or problem_of(operation_id, part, rules)

            if problem is not None:
                problems.append(f"{where}: {problem}")

    return problems
