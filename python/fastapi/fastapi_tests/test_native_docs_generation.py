"""`nativeDocs` and `frameworkDocs` at generation: the refusals by name, and the components the document file keeps."""

import copy
import dataclasses
from collections.abc import Mapping
from pathlib import Path

import pytest

from seampact.codegen.native_docs_file import reached_components
from seampact.fastapi.generator import FastApiGenerator
from seampact.fastapi.runtime import FrameworkDocs
from seampact.ir.config.json_value import JsonObject, JsonValue
from seampact.ir.config.yaml_reader import parse_config_text
from seampact.ir.read import read_ir
from seampact.ir.run.generator import FrameworkDocs as EntryFrameworkDocs
from seampact.ir.run.generator import GenerationRefusedError, NativeDocsDocument

from .test_golden import reference_entry

_DOCUMENT = "full"


@pytest.fixture
def seampact_document(repository_root: Path) -> JsonObject:
    text = (repository_root / f"fixtures/golden/reference/openapi/tasks.{_DOCUMENT}.yaml").read_text(encoding="utf-8")
    tree = parse_config_text(text, "tasks.full.yaml")
    assert not isinstance(tree, list) and isinstance(tree.value, dict)

    return tree.value


def _member(document: Mapping[str, object], key: str) -> dict[str, object]:
    value = document.get(key)
    assert isinstance(value, dict)

    return value


def _refusal_codes(
    artefacts: dict[str, JsonValue], native: NativeDocsDocument | None, repository_root: Path
) -> set[str]:
    generator = FastApiGenerator()
    text = (repository_root / "fixtures/golden/reference/tasks.ir.json").read_text(encoding="utf-8")
    entry = dataclasses.replace(reference_entry("tasks", artefacts=artefacts), native_docs=native)

    with pytest.raises(GenerationRefusedError) as refused:
        generator.generate(read_ir(text, generator.ir_support()), entry)

    return {problem.code for problem in refused.value.problems}


def test_nativedocs_without_a_document_or_with_a_document_lacking_an_operation_is_refused_by_name(
    repository_root: Path,
) -> None:
    empty = NativeDocsDocument(_DOCUMENT, {"openapi": "3.1.0", "paths": {}})

    assert _refusal_codes({"nativeDocs": True}, None, repository_root) == {"artefacts.nativeDocs.document-missing"}
    assert _refusal_codes({"nativeDocs": True}, empty, repository_root) == {"artefacts.nativeDocs.operation-missing"}


def test_the_framework_docs_switch_of_the_runtime_matches_the_entrys() -> None:
    assert [item.value for item in FrameworkDocs] == [item.value for item in EntryFrameworkDocs]


def test_only_the_components_the_operations_reach_are_kept() -> None:
    task: JsonValue = {"properties": {"owner": {"$ref": "#/components/schemas/User"}}}
    components: JsonObject = {
        "schemas": {
            "Task": task,
            "User": {"type": "object"},
            "Unused": {"type": "string"},
        },
        "responses": {"Problem": {"description": "problem"}, "Other": {"description": "other"}},
        "securitySchemes": {"user": {"type": "http", "scheme": "bearer"}, "service": {"type": "apiKey"}},
    }
    operation: JsonValue = {
        "operation": {
            "security": [{"user": []}],
            "responses": {
                "200": {"content": {"application/json": {"schema": {"$ref": "#/components/schemas/Task"}}}},
                "default": {"$ref": "#/components/responses/Problem"},
            },
        }
    }

    assert reached_components([operation], components) == {
        "responses": {"Problem": {"description": "problem"}},
        "schemas": {"Task": task, "User": {"type": "object"}},
        "securitySchemes": {"user": {"type": "http", "scheme": "bearer"}},
    }


def test_a_contract_schema_named_like_a_fastapi_component_is_refused_with_a_fix_that_applies(
    repository_root: Path, seampact_document: JsonObject
) -> None:
    document = copy.deepcopy(seampact_document)
    operation = next(
        item
        for path in _member(document, "paths").values()
        for item in _member({"p": path}, "p").values()
        if isinstance(item, dict) and "operationId" in item
    )
    operation["x-clash"] = {"$ref": "#/components/schemas/HTTPValidationError"}
    _member(_member(document, "components"), "schemas")["HTTPValidationError"] = {"type": "string"}

    generator = FastApiGenerator()
    text = (repository_root / "fixtures/golden/reference/tasks.ir.json").read_text(encoding="utf-8")
    entry = dataclasses.replace(
        reference_entry("tasks", artefacts={"nativeDocs": True}), native_docs=NativeDocsDocument(_DOCUMENT, document)
    )

    with pytest.raises(GenerationRefusedError) as refused:
        generator.generate(read_ir(text, generator.ir_support()), entry)

    [problem] = refused.value.problems
    assert problem.code == "artefacts.nativeDocs.component-clash"
    assert "HTTPValidationError" in problem.message
    assert "FastAPI" in problem.message
    assert "rename the schema" in problem.fix
    assert "nativeDocs" in problem.fix
