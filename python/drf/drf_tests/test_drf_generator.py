"""The DRF target: the reference contract against its golden packages, which ruff, `ruff format --check` and
`mypy --strict` with the Django and DRF stubs check as the generated code of an app, on Django 5.2 and 6.x; the
options and forms the target refuses by name; its discovery through the `seampact.generators` entry point. Set
`SEAMPACT_UPDATE_GOLDEN=1` to write the golden packages again."""

import json
import os
from importlib import metadata
from pathlib import Path

import pytest

from seampact.drf.generator import DrfGenerator
from seampact.drf.serializer_fields import RulesMode
from seampact.ir.config.json_value import JsonValue
from seampact.ir.model import ContractIR
from seampact.ir.read import read_ir
from seampact.ir.run.discovery import InstalledTarget, discover_target
from seampact.ir.run.generator import GenerationRefusedError, TargetEntry
from seampact.ir.run.matrix_framework import python_targets
from seampact.ir.write import GeneratedFile

_GOLDEN = Path(__file__).parent / "generated" / "reference"
_UPDATE = os.environ.get("SEAMPACT_UPDATE_GOLDEN") == "1"


def reference_ir(repository_root: Path, api: str) -> dict[str, JsonValue]:
    ir: dict[str, JsonValue] = json.loads(
        (repository_root / f"fixtures/golden/reference/{api}.ir.json").read_text(encoding="utf-8")
    )

    return ir


def contract(ir_json: dict[str, JsonValue]) -> ContractIR:
    return read_ir(json.dumps(ir_json), DrfGenerator().ir_support())


def generated_files(
    ir: ContractIR,
    options: dict[str, JsonValue] | None = None,
    artefacts: dict[str, JsonValue] | None = None,
    mount: str | None = None,
) -> list[GeneratedFile]:
    entry = TargetEntry(
        "reference",
        "pypi:seampact-drf",
        ir.api.id,
        None,
        options or {},
        artefacts or {},
        "/out",
        (),
        mount,
        python_targets()["pypi:seampact-drf"],
        (),
    )

    return list(DrfGenerator().generate(ir, entry))


def write_package(files: list[GeneratedFile], directory: Path) -> None:
    directory.mkdir(parents=True, exist_ok=True)

    for file in files:
        (directory / file.path).write_text(file.contents, encoding="utf-8")


@pytest.mark.parametrize(("api", "package"), [("tasks", "tasks"), ("tasksService", "tasks_service")])
def test_the_reference_contract_matches_its_golden_package(repository_root: Path, api: str, package: str) -> None:
    files = generated_files(contract(reference_ir(repository_root, api)))
    directory = _GOLDEN / package

    if _UPDATE:
        directory.mkdir(parents=True, exist_ok=True)

        for file in files:
            (directory / file.path).write_text(file.contents, encoding="utf-8")

    written = sorted(path.name for path in directory.glob("*.py"))

    assert [file.path for file in files] == written
    for file in files:
        assert file.contents == (directory / file.path).read_text(encoding="utf-8"), (
            f"{directory / file.path} differs; run with SEAMPACT_UPDATE_GOLDEN=1"
        )


def test_seampact_consistent_rules_are_generated_validators(repository_root: Path) -> None:
    native = {file.path: file.contents for file in generated_files(contract(reference_ir(repository_root, "tasks")))}
    consistent = {
        file.path: file.contents
        for file in generated_files(
            contract(reference_ir(repository_root, "tasks")), options={"rules": RulesMode.SEAMPACT_CONSISTENT.value}
        )
    }

    assert "min_length=" in native["drf.py"]
    assert "_drf_runtime.length(" not in native["drf.py"]
    assert "_drf_runtime.length(" in consistent["drf.py"]
    assert {path for path in native if native[path] != consistent[path]} == {"drf.py"}


def test_input_rules_add_the_settings_key_and_nothing_else(repository_root: Path) -> None:
    ir = contract(reference_ir(repository_root, "tasks"))
    off = {file.path: file.contents for file in generated_files(ir)}
    on = {file.path: file.contents for file in generated_files(ir, options={"inputRules": True})}

    assert "input_rules" not in off["settings.py"]
    assert "input_rules: _abc.Mapping[str, _abc.Mapping[str, str]]" in on["settings.py"]
    assert '"input_rules"' in on["settings.py"]
    assert {path for path in off if off[path] != on[path]} == {"settings.py"}


def _serializer_attributes_ir(repository_root: Path) -> dict[str, JsonValue]:
    """The reference contract reduced to `createTask`, whose body gains members named after serializer attributes."""
    ir = reference_ir(repository_root, "tasks")
    operations = ir["operations"]
    schemas = ir["schemas"]
    assert isinstance(operations, list) and isinstance(schemas, dict)
    create_task = schemas["CreateTask"]
    assert isinstance(create_task, dict) and isinstance(create_task["properties"], list)
    title = create_task["properties"][0]
    assert isinstance(title, dict)
    create_task["properties"] += [{**title, "name": name} for name in _SERIALIZER_ATTRIBUTES]
    ir["operations"] = [
        operation for operation in operations if isinstance(operation, dict) and operation["id"] == "createTask"
    ]

    return ir


_SERIALIZER_ATTRIBUTES = ("data", "errors", "fields")


def test_members_named_like_serializer_attributes_match_their_golden_package(repository_root: Path) -> None:
    files = generated_files(contract(_serializer_attributes_ir(repository_root)))
    directory = Path(__file__).parent / "generated" / "serializer_attributes" / "tasks"

    if _UPDATE:
        write_package(files, directory)

    for file in files:
        assert file.contents == (directory / file.path).read_text(encoding="utf-8"), f"{file.path} differs"


@pytest.mark.parametrize(
    ("options", "artefacts", "code"),
    [
        ({"handlers": "perOperation"}, {}, "options.handlers.unsupported"),
        ({"indent": 2}, {}, "options.indent.unsupported"),
        ({"rules": "strict"}, {}, "options.rules.invalid"),
        ({"inputRules": "yes"}, {}, "options.inputRules.invalid"),
        ({"catchAll": "no"}, {}, "options.catchAll.invalid"),
        ({"enumCase": "lower"}, {}, "options.naming.unsupported"),
        ({"layout": "flat"}, {}, "options.layout.unsupported"),
        ({"views": "async"}, {}, "options.unknown"),
        ({}, {"nativeDocs": True}, "artefacts.unknown"),
        ({}, {"accessHooks": False}, "artefacts.accessHooks.unsupported"),
        ({}, {"bootCheck": {"hooks": "warn"}}, "artefacts.bootCheck.hooks.warn.unsupported"),
        ({}, {"bootCheck": {"hooks": "on"}}, "artefacts.bootCheck.hooks.invalid"),
        ({}, {"bootCheck": {"hooks": "fail"}}, "artefacts.bootCheck.hooks.invalid"),
    ],
)
def test_options_and_artefacts_the_target_does_not_take_are_refused_by_name(
    repository_root: Path, options: dict[str, JsonValue], artefacts: dict[str, JsonValue], code: str
) -> None:
    with pytest.raises(GenerationRefusedError) as refused:
        generated_files(contract(reference_ir(repository_root, "tasks")), options, artefacts)

    assert [problem.code for problem in refused.value.problems] == [code]


def _refused_codes(ir_json: dict[str, JsonValue]) -> set[str]:
    with pytest.raises(GenerationRefusedError) as refused:
        generated_files(contract(ir_json))

    return {problem.code for problem in refused.value.problems}


def _operation(ir_json: dict[str, JsonValue], operation_id: str) -> dict[str, JsonValue]:
    operations = ir_json["operations"]
    assert isinstance(operations, list)
    found = next(item for item in operations if isinstance(item, dict) and item["id"] == operation_id)
    assert isinstance(found, dict)
    return found


@pytest.mark.parametrize("media", ["application/x-www-form-urlencoded", "multipart/form-data"])
def test_a_form_or_multipart_body_is_refused_by_name(repository_root: Path, media: str) -> None:
    ir_json = reference_ir(repository_root, "tasks")
    create_task_input = _operation(ir_json, "createTask")["input"]
    assert isinstance(create_task_input, dict)
    create_task_input["media"] = media

    assert _refused_codes(ir_json) == {"input.media.unsupported"}


def test_a_file_download_is_refused_by_name(repository_root: Path) -> None:
    ir_json = reference_ir(repository_root, "tasks")
    responses = _operation(ir_json, "getTask")["responses"]
    assert isinstance(responses, list)
    download = responses[0]
    assert isinstance(download, dict)
    download["shape"] = "binary"
    download["body"] = {"kind": "file", "media": ["application/pdf"]}
    del download["media"]

    assert "response.binary.unsupported" in _refused_codes(ir_json)


def test_a_query_list_in_brackets_form_is_refused_by_name(repository_root: Path) -> None:
    ir_json = reference_ir(repository_root, "tasks")
    query_params = _operation(ir_json, "listTasks")["params"]
    assert isinstance(query_params, dict)
    query = query_params["query"]
    assert isinstance(query, list)
    sort = next(param for param in query if isinstance(param, dict) and param["name"] == "sort")
    list_wire = sort["wire"]
    assert isinstance(list_wire, dict)
    list_wire["explode"] = True
    list_wire["brackets"] = True

    assert _refused_codes(ir_json) == {"query.list.brackets.unsupported"}


def test_a_union_schema_is_refused_by_name_and_no_file_is_written(repository_root: Path) -> None:
    ir = reference_ir(repository_root, "tasks")
    schemas = ir["schemas"]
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

    with pytest.raises(GenerationRefusedError, match=r"schema\.union\.unsupported .*/schemas/Choice"):
        generated_files(contract(ir))


def test_a_redirect_response_is_refused_by_name(repository_root: Path) -> None:
    ir = reference_ir(repository_root, "tasks")
    operations = ir["operations"]
    assert isinstance(operations, list)
    get_task = next(
        operation for operation in operations if isinstance(operation, dict) and operation["id"] == "getTask"
    )
    responses = get_task["responses"]
    assert isinstance(responses, list) and isinstance(responses[0], dict)
    responses[0]["shape"] = "redirect"

    with pytest.raises(GenerationRefusedError) as refused:
        generated_files(contract(ir))

    assert "response.redirect.unsupported" in {problem.code for problem in refused.value.problems}


def test_the_target_is_found_through_its_entry_point() -> None:
    found = discover_target("pypi:seampact-drf", "main", metadata.distributions())

    assert isinstance(found, InstalledTarget)
    assert isinstance(found.generator, DrfGenerator)


def test_the_matrix_checks_drf_by_major_with_django_as_a_companion() -> None:
    drf = python_targets()["pypi:seampact-drf"]

    assert [(framework.id, framework.floor, framework.tested) for framework in drf.frameworks] == [
        ("djangorestframework", "3.18", ("3",)),
        ("django", "5.2", ("5", "6")),
    ]
    assert drf.frameworks[1].is_below_floor(5, 1)
    assert drf.frameworks[1].unit_of(6, 1) == "6"


def _query_parameters(repository_root: Path, operation_id: str, names: list[str]) -> dict[str, JsonValue]:
    """The reference contract whose operation `operation_id` gains a text query parameter per name."""
    ir = reference_ir(repository_root, "tasks")
    operations = ir["operations"]
    assert isinstance(operations, list)

    for operation in operations:
        assert isinstance(operation, dict)
        params = operation["params"]
        assert isinstance(params, dict) and isinstance(params["query"], list)

        if operation["id"] == operation_id:
            params["query"] += [
                {"name": name, "required": False, "type": {"kind": "scalar", "refinements": {}, "type": "string"}}
                for name in names
            ]

    return ir


def test_two_parameters_of_one_part_with_one_attribute_are_refused_naming_both(repository_root: Path) -> None:
    with pytest.raises(GenerationRefusedError) as refused:
        generated_files(contract(_query_parameters(repository_root, "listChannels", ["2fa", "field_2fa"])))

    problems = [problem for problem in refused.value.problems if problem.code == "name.collision"]
    assert len(problems) == 1
    assert "/params/query/2" in problems[0].message and "/params/query/3" in problems[0].message


def _limit_refinements(repository_root: Path, type_use: dict[str, JsonValue]) -> dict[str, JsonValue]:
    """The reference contract whose `listChannels` query parameter `limit` has the type `type_use`."""
    ir = reference_ir(repository_root, "tasks")
    operations = ir["operations"]
    assert isinstance(operations, list)

    for operation in operations:
        assert isinstance(operation, dict)
        params = operation["params"]
        assert isinstance(params, dict) and isinstance(params["query"], list)

        for param in params["query"]:
            assert isinstance(param, dict)

            if operation["id"] == "listChannels" and param["name"] == "limit":
                param["type"] = type_use

    return ir


@pytest.mark.parametrize(
    ("type_use", "code"),
    [
        (
            {"kind": "scalar", "type": "integer", "refinements": {"exclusiveMinimum": "0"}},
            "rule.exclusiveMinimum.unsupported",
        ),
        ({"kind": "scalar", "type": "number", "refinements": {"multipleOf": "0.5"}}, "rule.multipleOf.unsupported"),
        (
            {"kind": "scalar", "type": "string", "format": "decimal", "refinements": {"minimum": "1"}},
            "rule.minimum.unsupported",
        ),
        (
            {"kind": "scalar", "type": "string", "format": "date-time", "refinements": {"maxLength": 40}},
            "rule.maxLength.unsupported",
        ),
    ],
)
def test_a_value_rule_drf_cannot_check_under_native_is_refused_at_generate(
    repository_root: Path, type_use: dict[str, JsonValue], code: str
) -> None:
    with pytest.raises(GenerationRefusedError) as refused:
        generated_files(contract(_limit_refinements(repository_root, type_use)))

    assert [problem.code for problem in refused.value.problems] == [code]


def test_a_fractional_bound_on_an_integer_use_becomes_the_nearest_whole_number_inside_it(repository_root: Path) -> None:
    type_use: dict[str, JsonValue] = {
        "kind": "scalar",
        "type": "integer",
        "refinements": {"minimum": "1.5", "maximum": "9.5"},
    }

    files = generated_files(contract(_limit_refinements(repository_root, type_use)))
    contents = "\n".join(file.contents for file in files)

    assert "min_value=2" in contents
    assert "max_value=9" in contents


def test_a_form_no_python_target_serves_is_refused_by_the_drf_target(repository_root: Path) -> None:
    ir_json = reference_ir(repository_root, "tasks")
    operations = ir_json["operations"]
    assert isinstance(operations, list) and isinstance(operations[0], dict)
    operations[0]["upstream"] = ["billing"]

    with pytest.raises(GenerationRefusedError) as refused:
        generated_files(contract(ir_json))

    assert {problem.code for problem in refused.value.problems} == {"upstream.unsupported"}


def test_an_entry_whose_target_has_no_matrix_row_is_refused_by_name(repository_root: Path) -> None:
    ir = contract(reference_ir(repository_root, "tasks"))
    entry = TargetEntry("reference", "pypi:seampact-drf", ir.api.id, None, {}, {}, "/out", (), None, None, ())

    with pytest.raises(GenerationRefusedError) as refused:
        DrfGenerator().generate(ir, entry)

    assert {problem.code for problem in refused.value.problems} == {"config.matrix.row-missing"}


def test_the_generator_names_the_identity_headers_it_leaves_to_the_handler(repository_root: Path) -> None:
    ir = contract(reference_ir(repository_root, "tasksService"))
    entry = TargetEntry("reference", "pypi:seampact-drf", ir.api.id, None, {}, {}, "/out", (), None, None, ())

    warnings = DrfGenerator().handler_warnings(ir, entry)

    assert {warning.code for warning in warnings} == {"identity.headers.handler"}
    assert all(
        warning.where is not None and "entry 'reference' api 'tasksService'" in warning.where for warning in warnings
    )
