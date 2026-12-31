"""An empty credential is an absent one: it reaches no hook, and beside a cookie it leaves the CSRF header required."""

import asyncio
import copy
import dataclasses
from dataclasses import dataclass, field

import pytest

from seampact.codegen.runtime.access_steps import (
    AccessHooks,
    AccessState,
    CredentialsType,
    HookCaller,
    run_access_steps,
)
from seampact.codegen.runtime.contract import ApiContract
from seampact.codegen.runtime.failures import ContractRefusal
from seampact.codegen.runtime.ir_view import IrJson
from seampact.hooks import AuthenticateRequest, AuthenticateResult, RequestView, authenticate_result

_IMPORT_TASKS = "importTasks"
_EMPTY_VALUES = pytest.mark.parametrize(
    "value", ["", "  ", ", "], ids=["empty", "blank", "the empty values of a repeated header, joined"]
)


@dataclass
class _Authenticator:
    heard: list[AuthenticateRequest] = field(default_factory=list)

    def authenticate(self, request: AuthenticateRequest, /) -> AuthenticateResult:
        self.heard.append(request)
        return authenticate_result.Authenticated(principal="alice")


@pytest.fixture
def import_contract(tasks_contract: ApiContract) -> ApiContract:
    """The `tasks` api with one more write, `importTasks`, whose caller sends an api key or the session cookie."""
    ir_view: dict[str, IrJson] = copy.deepcopy(dict(tasks_contract.ir_view))
    schemes, identities, operations = ir_view["schemes"], ir_view["identities"], ir_view["operations"]
    assert isinstance(schemes, dict)
    assert isinstance(identities, dict)
    assert isinstance(operations, list)

    schemes["importKey"] = {"id": "importKey", "kind": "header", "name": "X-Api-Key"}
    schemes["importCookie"] = {"id": "importCookie", "kind": "cookie", "name": "sid"}
    identities["importer"] = {"id": "importer"}
    operations.append(
        {
            "id": _IMPORT_TASKS,
            "access": {"kind": "required", "identity": "importer", "schemes": ["importKey", "importCookie"]},
            "csrf": {"header": "X-Csrf"},
            "errors": [{"code": "api.unauthenticated"}, {"code": "api.csrf_invalid"}],
        }
    )

    return dataclasses.replace(tasks_contract, ir_view=ir_view)


def _run(contract: ApiContract, headers: dict[str, tuple[str, ...]], call: HookCaller) -> list[AuthenticateRequest]:
    authenticator = _Authenticator()
    attributes = {"importKey": "key", "importCookie": "cookie"}
    state = AccessState(
        contract=contract,
        operation_id=_IMPORT_TASKS,
        credentials_types={"importer": CredentialsType(build=dict, attributes=attributes)},
        raw_parameters={},
        request=RequestView(method="POST", path="/v1/imports", headers=headers),
        body=None,
    )
    hooks = AccessHooks(authenticate={"importer": authenticator}, deciders={}, scope_resolvers={})

    asyncio.run(run_access_steps(state, hooks, call))

    return authenticator.heard


@_EMPTY_VALUES
def test_an_empty_api_key_beside_the_cookie_leaves_the_csrf_header_required(
    import_contract: ApiContract, hook_caller: HookCaller, value: str
) -> None:
    with pytest.raises(ContractRefusal) as refused:
        _run(import_contract, {"cookie": ("sid=abc",), "x-api-key": (value,)}, hook_caller)

    assert refused.value.code == "api.csrf_invalid"


@_EMPTY_VALUES
def test_an_empty_csrf_header_beside_the_cookie_is_refused(
    import_contract: ApiContract, hook_caller: HookCaller, value: str
) -> None:
    with pytest.raises(ContractRefusal) as refused:
        _run(import_contract, {"cookie": ("sid=abc",), "x-csrf": (value,)}, hook_caller)

    assert refused.value.code == "api.csrf_invalid"


@_EMPTY_VALUES
@pytest.mark.parametrize(("header", "prefix"), [("cookie", "sid="), ("x-api-key", "")], ids=["cookie", "api key"])
def test_an_empty_credential_alone_is_unauthenticated(
    import_contract: ApiContract, hook_caller: HookCaller, header: str, prefix: str, value: str
) -> None:
    with pytest.raises(ContractRefusal) as refused:
        _run(import_contract, {header: (f"{prefix}{value}",)}, hook_caller)

    assert refused.value.code == "api.unauthenticated"


def test_an_empty_cookie_is_left_out_of_the_credentials_the_hook_receives(
    import_contract: ApiContract, hook_caller: HookCaller
) -> None:
    heard = _run(import_contract, {"cookie": ("sid=",), "x-api-key": ("key-1",)}, hook_caller)

    assert [request.credentials for request in heard] == [{"key": "key-1", "cookie": None}]
