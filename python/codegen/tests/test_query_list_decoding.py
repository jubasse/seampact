"""A query list of scalars or enums at run time, in the `repeat` form (repeated keys) and the `comma` form (one
comma-separated value): each item decoded and checked like a scalar parameter."""

from collections.abc import Mapping
from enum import StrEnum
from typing import Annotated, Final

import pydantic
import pytest

import seampact.codegen.runtime.pydantic as type_layer
from seampact.codegen.runtime.input_decoding import Issue
from seampact.codegen.runtime.pydantic.issues import part_issues
from seampact.codegen.runtime.wire_values import list_items, query_value, raw_query

_INTEGER: Final = {"kind": "scalar", "type": "integer", "refinements": {}}
_STATE: Final = {"kind": "enum", "enum": "TaskState"}
_REPEAT: Final = {"kind": "list", "style": "form", "explode": True, "brackets": False}
_COMMA: Final = {"kind": "list", "style": "form", "explode": False, "brackets": False}


class _TaskState(StrEnum):
    OPEN = "open"
    DONE = "done"


class _ListTasksQuery(pydantic.BaseModel):
    model_config = pydantic.ConfigDict(extra="forbid")

    state: list[Annotated[_TaskState, type_layer.enum_from_wire(_TaskState)]] | None = None
    score: list[type_layer.WholeNumber] | None = None


def _decoded(raw: str, wires: Mapping[str, object], types: Mapping[str, object]) -> dict[str, object]:
    return {name: query_value(list_items(values, wires[name]), types[name]) for name, values in raw_query(raw).items()}


def test_repeated_keys_and_a_comma_value_decode_each_item_by_its_type() -> None:
    wires = {"state": _REPEAT, "score": _COMMA}
    types = {"state": {"kind": "array", "items": _STATE}, "score": {"kind": "array", "items": _INTEGER}}

    decoded = _decoded("state=open&score=1,20&state=done", wires, types)

    assert decoded == {"state": ["open", "done"], "score": [1, 20]}
    assert _ListTasksQuery.model_validate(decoded, strict=True) == _ListTasksQuery(
        state=[_TaskState.OPEN, _TaskState.DONE], score=[1, 20]
    )


def test_an_invalid_item_is_one_issue_at_its_index() -> None:
    wires = {"state": _REPEAT, "score": _COMMA}
    types = {"state": {"kind": "array", "items": _STATE}, "score": {"kind": "array", "items": _INTEGER}}
    decoded = _decoded("state=open&state=lost&score=1,ten", wires, types)

    with pytest.raises(pydantic.ValidationError) as refused:
        _ListTasksQuery.model_validate(decoded, strict=True)

    issues = part_issues("query", {"state": "state", "score": "score"}, refused.value)

    assert issues == [Issue("query", "/state/1", "enum"), Issue("query", "/score/1", "type")]
