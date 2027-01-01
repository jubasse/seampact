//! `native_docs.json` of a small seampact OpenAPI document, compared with the file the 1.x
//! generator wrote for it (`json.dumps` with sorted keys and two-space indentation).

use seampact_family_python::{FrameworkDocument, NATIVE_DOCS_FILE, native_docs_file};
use seampact_json::JsonValue;
use seampact_plan::server_forms::Refusals;
use seampact_target::{NativeDocsDocument, TargetId};
use seampact_target_testing::TestResult;

const DOCUMENT: &str = r##"{
  "paths": {
    "/v1/tasks/{id}": {
      "get": {
        "operationId": "getTask",
        "security": [
          {
            "bearer": []
          }
        ],
        "responses": {
          "200": {
            "content": {
              "application/json": {
                "schema": {
                  "$ref": "#/components/schemas/Task"
                }
              }
            }
          }
        }
      },
      "put": {
        "operationId": "putTask",
        "responses": {
          "204": {
            "description": "\u00e9 ok"
          }
        }
      }
    },
    "/v1/ping": {
      "get": {
        "operationId": "ping"
      }
    }
  },
  "components": {
    "schemas": {
      "Task": {
        "type": "object",
        "properties": {
          "state": {
            "$ref": "#/components/schemas/State"
          },
          "n": {
            "type": "number",
            "maximum": 1.5
          }
        }
      },
      "State": {
        "type": "string",
        "enum": [
          "open",
          "done"
        ]
      },
      "Unused": {
        "type": "string"
      }
    },
    "securitySchemes": {
      "bearer": {
        "type": "http",
        "scheme": "bearer"
      },
      "other": {
        "type": "http",
        "scheme": "basic"
      }
    }
  }
}"##;
const EXPECTED: &str = r##"{
  "components": {
    "schemas": {
      "State": {
        "enum": [
          "open",
          "done"
        ],
        "type": "string"
      },
      "Task": {
        "properties": {
          "n": {
            "maximum": 1.5,
            "type": "number"
          },
          "state": {
            "$ref": "#/components/schemas/State"
          }
        },
        "type": "object"
      }
    },
    "securitySchemes": {
      "bearer": {
        "scheme": "bearer",
        "type": "http"
      }
    }
  },
  "operations": {
    "getTask": {
      "method": "get",
      "operation": {
        "operationId": "getTask",
        "responses": {
          "200": {
            "content": {
              "application/json": {
                "schema": {
                  "$ref": "#/components/schemas/Task"
                }
              }
            }
          }
        },
        "security": [
          {
            "bearer": []
          }
        ]
      },
      "path": "/v1/tasks/{id}"
    },
    "ping": {
      "method": "get",
      "operation": {
        "operationId": "ping"
      },
      "path": "/v1/ping"
    }
  }
}
"##;

fn document(name: Option<&str>) -> TestResult<NativeDocsDocument> {
    let JsonValue::Object(document) =
        JsonValue::try_from(serde_json::from_str::<serde_json::Value>(DOCUMENT)?)?
    else {
        return Err("the document is an object".into());
    };

    Ok(NativeDocsDocument {
        name: name.map(str::to_owned),
        document,
    })
}

const FASTAPI: FrameworkDocument<'static> = FrameworkDocument {
    target: "fastapi",
    framework: "FastAPI",
    owned_schemas: &["HTTPValidationError"],
};

#[test]
fn the_file_holds_the_kept_operations_and_the_components_they_reach() -> TestResult {
    let mut refusals = Refusals::new(TargetId::new("fastapi"));
    let native = document(Some("main"))?;
    let file = native_docs_file(Some(&native), &["getTask", "ping"], &FASTAPI, &mut refusals)
        .ok_or("the file is written")?;

    assert!(refusals.is_empty());
    assert_eq!(file.path, NATIVE_DOCS_FILE);
    assert_eq!(file.contents, EXPECTED);

    Ok(())
}

#[test]
fn a_missing_document_or_operation_or_a_clashing_component_is_refused() -> TestResult {
    let mut refusals = Refusals::new(TargetId::new("fastapi"));
    let native = document(None)?;
    let clashing = FrameworkDocument {
        owned_schemas: &["State"],
        ..FASTAPI
    };

    assert!(native_docs_file(None, &["ping"], &FASTAPI, &mut refusals).is_none());
    assert!(native_docs_file(Some(&native), &["ping", "gone"], &FASTAPI, &mut refusals).is_none());
    assert!(native_docs_file(Some(&native), &["getTask"], &clashing, &mut refusals).is_none());

    let found = refusals.into_refusals();
    let codes: Vec<&str> = found.iter().map(|refusal| refusal.code.as_str()).collect();

    assert_eq!(
        codes,
        [
            "artefacts.nativeDocs.document-missing",
            "artefacts.nativeDocs.operation-missing",
            "artefacts.nativeDocs.component-clash",
        ]
    );
    assert_eq!(
        found[1].message,
        "The seampact OpenAPI document '(the api)' holds no operation 'gone', which the entry generates."
    );
    assert_eq!(
        found[0].fix,
        "Update seampact-compiler to the release of seampact-fastapi, whose binary writes the document."
    );

    Ok(())
}
