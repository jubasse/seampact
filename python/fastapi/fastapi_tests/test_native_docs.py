"""FastAPI's own document as the entry asks (ADR 0026 "Native docs"): with `nativeDocs`, `/openapi.json` describes
each contract route with seampact's operation object at the path it serves; with `frameworkDocs: off`, FastAPI's
documentation routes are gone."""

import dataclasses
import importlib
from collections.abc import Mapping
from pathlib import Path
from typing import Final

import fastapi
import pytest
from fastapi.testclient import TestClient

from seampact.codegen.runtime.native_docs import NativeDocs, NativeDocsError, NativeOperation, read_native_docs
from seampact.fastapi.runtime import ApiBinding, FrameworkDocs
from seampact.fastapi.runtime.framework_document import complete_framework_document

_PLAIN: Final = "fastapi_tests.generated.reference.tasks"
_WITH_NATIVE_DOCS: Final = "fastapi_tests.behaviour.generated.tasks"
_DOCS_ROUTES = ("/openapi.json", "/docs", "/redoc", "/docs/oauth2-redirect")


def _bound_app(package: str, framework_docs: FrameworkDocs = FrameworkDocs.KEEP) -> fastapi.FastAPI:
    """The `tasks` api of `package` bound into an app, its boot check passed by hand."""
    placement = importlib.import_module(f"{package}.fastapi")
    app = fastapi.FastAPI()
    handlers = placement.TasksHandlerFactories(
        tasks=object, drafts=object, channels=object, preferences=object, app=object, hooks=object
    )

    with pytest.MonkeyPatch.context() as patch:
        patch.setattr(placement, "PLACEMENT", dataclasses.replace(placement.PLACEMENT, framework_docs=framework_docs))
        placement.bind_tasks(app, handlers=handlers)

    _binding(app).boot_problems = []

    return app


def _binding(app: fastapi.FastAPI) -> ApiBinding:
    binding = app.user_middleware[0].kwargs["binding"]
    assert isinstance(binding, ApiBinding)

    return binding


def _member(document: Mapping[str, object], key: str) -> dict[str, object]:
    value = document.get(key)
    assert isinstance(value, dict)

    return value


def _operations_by_id(document: Mapping[str, object]) -> dict[str, object]:
    paths = _member(document, "paths")

    return {
        operation["operationId"]: operation
        for path in paths
        for operation in _member(paths, path).values()
        if isinstance(operation, dict) and "operationId" in operation
    }


def test_nativedocs_puts_seampacts_operation_objects_into_fastapis_document() -> None:
    """Proves the serving; crates/family-python/tests/native_docs_file.rs proves what the file holds."""
    native = read_native_docs(Path(__file__).parent / "behaviour/generated/tasks/native_docs.json")
    client = TestClient(_bound_app(_WITH_NATIVE_DOCS))

    served = client.get("/openapi.json").json()

    assert _operations_by_id(served) == {name: item.operation for name, item in native.operations.items()}
    paths = _member(served, "paths")
    assert {(path, method) for path in paths for method in _member(paths, path)} == {
        (item.path, item.method) for item in native.operations.values()
    }
    assert native.components["schemas"].items() <= _member(_member(served, "components"), "schemas").items()
    assert client.get("/docs").status_code == 200


def test_without_nativedocs_fastapis_document_holds_no_contract_route() -> None:
    client = TestClient(_bound_app(_PLAIN))

    assert client.get("/openapi.json").json().get("paths", {}) == {}


def test_frameworkdocs_off_serves_none_of_fastapis_documentation_routes() -> None:
    client = TestClient(_bound_app(_PLAIN, FrameworkDocs.OFF))

    assert [client.get(path).status_code for path in _DOCS_ROUTES] == [404] * len(_DOCS_ROUTES)


def test_a_component_the_apps_document_holds_with_another_value_is_refused_naming_it() -> None:
    app = _bound_app(_PLAIN)
    binding = _binding(app)
    clashing: dict[str, dict[str, object]] = {"schemas": {"HTTPValidationError": {"type": "string"}}}
    operations = {
        route.operation_id: NativeOperation("/v1/health", "get", {"operationId": route.operation_id})
        for route in binding.placement.routes
    }

    @app.get("/v2/form")
    def form(item: int) -> int:
        return item

    complete_framework_document(binding, NativeDocs(operations, clashing))

    with pytest.raises(NativeDocsError, match="component schemas 'HTTPValidationError'"):
        app.openapi()


def test_a_contract_route_missing_from_native_docs_json_fails_at_boot_naming_the_fix() -> None:
    app = _bound_app(_PLAIN)
    binding = _binding(app)

    with pytest.raises(NativeDocsError, match=r"no operation '.+'.*run `seampact generate`"):
        complete_framework_document(binding, NativeDocs({}, {}))


def test_a_native_docs_json_operation_without_a_path_or_method_does_not_read(tmp_path: Path) -> None:
    file = tmp_path / "native_docs.json"
    file.write_text('{"operations": {"health": {"operation": {}}}, "components": {}}', encoding="utf-8")

    with pytest.raises(NativeDocsError, match=r"'health'.*'path'.*run `seampact generate`"):
        read_native_docs(file)
