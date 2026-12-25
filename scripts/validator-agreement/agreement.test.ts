import { beforeAll, describe, expect, it } from "vitest";
import { REPO_ROOT } from "../shared/repo-root.ts";
import {
  ADR_0003_CASES,
  ADR_0015_CASES,
  type AgreementFiles,
  type AgreementRow,
  agreementIrProblems,
  agreementProblems,
  agreementRows,
  type JsonObject,
  readAgreementContract,
  readAgreementFiles,
} from "./agreement.ts";
import { createAgreementProject } from "./agreement-project.ts";

const contract = readAgreementContract(REPO_ROOT);
const files = readAgreementFiles(REPO_ROOT);

function committedRows(): AgreementRow[] {
  return structuredClone(agreementRows(files.table));
}

function rowNamed(rows: AgreementRow[], id: string): AgreementRow {
  const row = rows.find((each) => each.id === id);

  if (row === undefined) throw new Error(`${id} is not a row of the committed table`);

  return row;
}

function tableOf(rows: readonly object[]): AgreementFiles {
  return { ...files, table: { rows } };
}

describe("validator agreement table", () => {
  it("validator agreement table is complete", () => {
    expect(agreementProblems(files, contract)).toEqual([]);
  });

  it("holds a row for every case of ADR 0015 and of ADR 0003", () => {
    const present = new Set(agreementRows(files.table).map((row) => row.case));

    expect([...ADR_0015_CASES, ...ADR_0003_CASES].filter((name) => !present.has(name))).toEqual([]);
  });

  it("refuses a row that names a schema the contract does not declare", () => {
    const rows = committedRows();

    rowNamed(rows, "Notice.assigned").schema = "Nothing";

    expect(agreementProblems(tableOf(rows), contract)).toContain(
      "Notice.assigned: schema Nothing is not declared in the contract",
    );
  });

  it("refuses a row whose direction no route uses", () => {
    const withoutRoutes = { ...contract, surfaces: {} };

    expect(agreementProblems(files, withoutRoutes)).toContain(
      "Notice.assigned: no route of the contract uses Notice as input",
    );
  });

  it("refuses a table that lacks a listed case", () => {
    const rows = committedRows();

    for (const row of rows) if (row.case === "opaque-value") delete row.case;

    expect(agreementProblems(tableOf(rows), contract)).toEqual([
      "no row for the case opaque-value",
    ]);
  });

  it("refuses two rows with one id", () => {
    const rows = committedRows();

    rows.push({ ...rowNamed(rows, "Notice.assigned") });

    expect(agreementProblems(tableOf(rows), contract)).toEqual([
      "Notice.assigned: the id is used by more than one row",
    ]);
  });

  it("refuses a row that breaks the table schema, naming its pointer", () => {
    const rows = committedRows();
    const pointer = `/rows/${rows.length}/expected`;

    const broken = { ...rowNamed(rows, "Notice.assigned"), id: "Notice.broken", expected: "maybe" };

    expect(agreementProblems(tableOf([...rows, broken]), contract)).toContainEqual(
      expect.stringMatching(new RegExp(`^table\\.json${pointer}: `)),
    );
  });

  it("refuses payload text that is not JSON", () => {
    const rows = committedRows();

    rowNamed(rows, "Quantity.float-spelling").payloadText = "{count:";

    expect(agreementProblems(tableOf(rows), contract)).toEqual([
      "Quantity.float-spelling: payloadText is not JSON text",
    ]);
  });

  it("refuses a received value on a refused payload", () => {
    const rows = committedRows();

    rowNamed(rows, "StrictKeys.root-unknown-key").received = { label: "a" };

    expect(agreementProblems(tableOf(rows), contract)).toEqual([
      "StrictKeys.root-unknown-key: only an accepted input has a received value",
    ]);
  });
});

describe("validator agreement table on the compiled IR", () => {
  let ir: JsonObject;

  beforeAll(() => {
    const project = createAgreementProject([]);

    try {
      ir = project.compileIr();
    } finally {
      project.remove();
    }
  });

  it("validator agreement table rows name a schema and direction of the IR", () => {
    expect(agreementIrProblems(files.table, ir, contract)).toEqual([]);
  });

  it("names a row whose direction the IR schema lacks", () => {
    const rows = committedRows();
    const row = rowNamed(rows, "Notice.assigned");

    row.schema = "ApiPayloadTooLargeParams";
    row.direction = "input";

    expect(agreementIrProblems({ rows }, ir, contract)).toEqual([
      "Notice.assigned: the IR schema ApiPayloadTooLargeParams has no input direction",
    ]);
  });

  it("names a row whose schema the IR does not hold", () => {
    const rows = committedRows();

    rowNamed(rows, "Notice.assigned").schema = "Missing";

    expect(agreementIrProblems({ rows }, ir, contract)).toEqual([
      "Notice.assigned: the IR holds no schema Missing",
    ]);
  });
});
