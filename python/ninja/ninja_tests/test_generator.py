"""The ninja target found through its entry point; its options, artefacts and forms refused by name, the shared kept
forms among them."""

import dataclasses
import json
import os
import subprocess
import sys
from collections.abc import Mapping
from importlib import metadata
from pathlib import Path

import pytest

from seampact.ir.config.json_value import JsonValue
from seampact.ir.read import read_ir
from seampact.ir.run.discovery import InstalledTarget, discover_target
from seampact.ir.run.generator import GenerationRefusedError
from seampact.ninja.generator import NinjaGenerator

from .test_golden import reference_entry


def _ir_json(repository_root: Path) -> dict[str, JsonValue]:
    loaded: dict[str, JsonValue] = json.loads(
        (repository_root / "fixtures/golden/reference/tasks.ir.json").read_text(encoding="utf-8")
    )
    return loaded


def _operation(ir_json: dict[str, JsonValue], operation_id: str) -> dict[str, JsonValue]:
    operations = ir_json["operations"]
    assert isinstance(operations, list)
    found = next(item for item in operations if isinstance(item, dict) and item["id"] == operation_id)
    assert isinstance(found, dict)
    return found


def _refusal_codes(
    ir_json: dict[str, JsonValue],
    options: Mapping[str, JsonValue] | None = None,
    artefacts: Mapping[str, JsonValue] | None = None,
) -> set[str]:
    generator = NinjaGenerator()
    ir = read_ir(json.dumps(ir_json), generator.ir_support())

    with pytest.raises(GenerationRefusedError) as refused:
        generator.generate(ir, reference_entry("tasks", options, artefacts))

    return {problem.code for problem in refused.value.problems}


def test_the_generator_is_found_through_its_entry_point() -> None:
    found = discover_target("pypi:seampact-ninja", "reference", metadata.distributions())

    assert isinstance(found, InstalledTarget)
    assert isinstance(found.generator, NinjaGenerator)


def test_the_generator_imports_without_django_settings_or_ninja() -> None:
    # `seampact generate` runs outside any Django project, where importing Ninja fails on unconfigured settings.
    environment = {name: value for name, value in os.environ.items() if name != "DJANGO_SETTINGS_MODULE"}
    probe = "import sys, seampact.ninja.generator; print('ninja' in sys.modules)"
    finished = subprocess.run(
        [sys.executable, "-c", probe], capture_output=True, text=True, env=environment, check=False
    )

    assert finished.returncode == 0, finished.stderr
    assert finished.stdout.strip() == "False"


def test_options_outside_the_target_are_refused_by_name(repository_root: Path) -> None:
    options: dict[str, JsonValue] = {
        "handlers": "perOperation",
        "indent": 2,
        "layout": "flat",
        "suffixes": {},
        "rules": "loose",
        "inputRules": "yes",
        "views": "threads",
        "catchAll": "yes",
        "routes": "file",
    }

    assert _refusal_codes(_ir_json(repository_root), options=options) == {
        "options.handlers.unsupported",
        "options.indent.unsupported",
        "options.layout.unsupported",
        "options.naming.unsupported",
        "options.rules.invalid",
        "options.inputRules.invalid",
        "options.views.invalid",
        "options.catchAll.invalid",
        "options.unknown",
    }


def test_an_unknown_option_is_refused_with_the_list_the_target_takes(repository_root: Path) -> None:
    generator = NinjaGenerator()
    ir = read_ir(json.dumps(_ir_json(repository_root)), generator.ir_support())

    with pytest.raises(GenerationRefusedError) as refused:
        generator.generate(ir, reference_entry("tasks", {"routes": "file"}))

    [problem] = refused.value.problems
    assert problem.message == (
        "The option 'routes' is not one the ninja target knows; it takes 'handlers', 'indent', 'rules', "
        "'inputRules', 'views', 'responses', 'bodyValidation', 'frameworkEtag', 'catchAll'."
    )


def test_artefacts_the_target_does_not_take_are_refused_by_name(repository_root: Path) -> None:
    artefacts: dict[str, JsonValue] = {"nativeDocs": "yes", "accessHooks": False, "bootCheck": {"hooks": "warn"}}

    assert _refusal_codes(_ir_json(repository_root), artefacts=artefacts) == {
        "artefacts.unknown",
        "artefacts.accessHooks.unsupported",
        "artefacts.bootCheck.hooks.warn.unsupported",
    }


def test_an_entry_whose_target_has_no_matrix_row_is_refused_by_name(repository_root: Path) -> None:
    generator = NinjaGenerator()
    ir = read_ir(json.dumps(_ir_json(repository_root)), generator.ir_support())

    with pytest.raises(GenerationRefusedError) as refused:
        generator.generate(ir, dataclasses.replace(reference_entry("tasks"), matrix=None))

    assert {problem.code for problem in refused.value.problems} == {"config.matrix.row-missing"}


def test_framework_docs_off_names_ninjas_own_switch() -> None:
    fix = NinjaGenerator().framework_docs_off_fix()

    assert fix is not None
    assert "NinjaAPI(docs_url=None, openapi_url=None)" in fix


def test_contract_forms_the_target_does_not_serve_are_refused_by_name(repository_root: Path) -> None:
    ir_json = _ir_json(repository_root)
    create_task = _operation(ir_json, "createTask")
    create_task_input = create_task["input"]
    assert isinstance(create_task_input, dict)
    create_task_input["media"] = "multipart/form-data"

    assert _refusal_codes(ir_json) == {"input.media.unsupported"}


def test_a_form_body_is_refused_by_name(repository_root: Path) -> None:
    ir_json = _ir_json(repository_root)
    create_task_input = _operation(ir_json, "createTask")["input"]
    assert isinstance(create_task_input, dict)
    create_task_input["media"] = "application/x-www-form-urlencoded"

    assert _refusal_codes(ir_json) == {"input.media.unsupported"}


def test_a_file_download_is_refused_by_name(repository_root: Path) -> None:
    ir_json = _ir_json(repository_root)
    responses = _operation(ir_json, "getTask")["responses"]
    assert isinstance(responses, list)
    download = responses[0]
    assert isinstance(download, dict)
    download["shape"] = "binary"
    download["body"] = {"kind": "file", "media": ["application/pdf"]}
    del download["media"]

    assert "response.binary.unsupported" in _refusal_codes(ir_json)


def test_a_query_list_in_brackets_form_is_refused_by_name(repository_root: Path) -> None:
    ir_json = _ir_json(repository_root)
    query_params = _operation(ir_json, "listTasks")["params"]
    assert isinstance(query_params, dict)
    query = query_params["query"]
    assert isinstance(query, list)
    sort = next(param for param in query if isinstance(param, dict) and param["name"] == "sort")
    list_wire = sort["wire"]
    assert isinstance(list_wire, dict)
    list_wire["explode"] = True
    list_wire["brackets"] = True

    assert _refusal_codes(ir_json) == {"query.list.brackets.unsupported"}


def test_a_union_and_a_redirect_response_are_refused_by_name(repository_root: Path) -> None:
    ir_json = _ir_json(repository_root)
    schemas = ir_json["schemas"]
    assert isinstance(schemas, dict)
    schemas["Choice"] = {
        "kind": "union",
        "tag": {"in": "body", "property": "kind"},
        "id": "Choice",
        "name": {"role": "schema", "segments": ["choice"]},
        "variants": [],
        "directions": [],
        "examples": [],
        "docs": {},
        "extensions": {},
        "origin": {"layer": "api", "pointer": "/schemas/Choice"},
    }
    responses = _operation(ir_json, "getTask")["responses"]
    assert isinstance(responses, list) and isinstance(responses[0], dict)
    responses[0]["shape"] = "redirect"

    assert _refusal_codes(ir_json) == {"schema.union.unsupported", "response.redirect.unsupported"}


def test_the_forms_no_python_target_serves_are_refused_by_name(repository_root: Path) -> None:
    ir_json = _ir_json(repository_root)
    _operation(ir_json, "getTask")["upstream"] = ["billing"]

    assert _refusal_codes(ir_json) == {"upstream.unsupported"}


def test_the_generator_names_the_identity_headers_it_leaves_to_the_handler(repository_root: Path) -> None:
    generator = NinjaGenerator()
    text = (repository_root / "fixtures/golden/reference/tasksService.ir.json").read_text(encoding="utf-8")

    warnings = generator.handler_warnings(read_ir(text, generator.ir_support()), reference_entry("tasksService"))

    assert {warning.code for warning in warnings} == {"identity.headers.handler"}
    assert all(
        warning.where is not None and "entry 'reference' api 'tasksService'" in warning.where for warning in warnings
    )
