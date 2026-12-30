"""The policies and part members the runtime reads from a contract, on a contract built by hand."""

import pytest

from seampact.codegen.runtime.contract import HEADER_PART, PATH_PART, ApiContract
from seampact.codegen.runtime.ir_view import IrJson


def _hand_built_contract(*, unknown_query: str, unknown_keys: dict[str, IrJson]) -> ApiContract:
    operation: dict[str, IrJson] = {
        "id": "list",
        "method": "GET",
        "path": "/items",
        "surface": "public",
        "unknownQuery": {"policy": unknown_query},
        "input": {"schema": {"unknownKeys": unknown_keys}},
    }

    return ApiContract(
        api="items",
        generated_by="test",
        mount="",
        ir_view={"api": {"surfaces": {"public": {"prefix": ""}}}, "operations": [operation]},
        members={},
        operation_members={"list": {PATH_PART: {"id": "id"}}},
    )


@pytest.mark.parametrize(("policy", "ignored"), [("ignore", True), ("refuse", False)])
def test_the_unknown_query_policy_ignores_only_when_the_operation_says_ignore(policy: str, ignored: bool) -> None:
    contract = _hand_built_contract(unknown_query=policy, unknown_keys={})

    assert contract.ignores_unknown_query("list") is ignored


@pytest.mark.parametrize("policy", ["ignore", "keep", "refuse"])
def test_the_unknown_keys_policy_is_the_one_the_operation_declares(policy: str) -> None:
    contract = _hand_built_contract(unknown_query="refuse", unknown_keys={"policy": policy})

    assert contract.unknown_keys_policy("list") == policy


def test_the_unknown_keys_policy_defaults_to_refuse() -> None:
    contract = _hand_built_contract(unknown_query="refuse", unknown_keys={})

    assert contract.unknown_keys_policy("list") == "refuse"


def test_an_unknown_part_name_is_refused_naming_the_known_parts() -> None:
    contract = _hand_built_contract(unknown_query="refuse", unknown_keys={})

    with pytest.raises(ValueError, match=r"Unknown part 'headers'.*path, query, header, proofs"):
        contract.part_members("list", "headers")

    assert dict(contract.part_members("list", PATH_PART)) == {"id": "id"}
    assert dict(contract.part_members("list", HEADER_PART)) == {}
