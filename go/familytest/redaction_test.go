package familytest_test

import (
	"bytes"
	"encoding/json/jsontext"
	"fmt"
	"log/slog"
	"strconv"
	"strings"
	"testing"

	"github.com/jubasse/seampact/go/familytest/generated/secrets/schemas"
	"github.com/jubasse/seampact/go/seampact/v2"
)

const (
	secretText  = "s3cret"
	secretCount = int64(987654321)
	shownText   = "shown"
)

func secretKey() schemas.Key { return schemas.Key{Name: shownText, SecretText: secretText} }

func hiddenUnderEveryPresence() schemas.Hidden {
	text, count, level := secretText, secretCount, schemas.Level(secretText)
	labels, payload := []string{secretText}, jsontext.Value(`"`+secretText+`"`)
	plain := schemas.Plain{Name: secretText, Size: &count}

	return schemas.Hidden{
		RequiredText: text, OptionalText: &text, NullableText: &text, EitherText: seampact.Some(text),
		RequiredCount: count, OptionalCount: &count, NullableCount: &count, EitherCount: seampact.Some(count),
		RequiredLevel: level, OptionalLevel: &level, NullableLevel: &level, EitherLevel: seampact.Some(level),
		RequiredLabels: labels, OptionalLabels: labels, NullableLabels: &labels, EitherLabels: seampact.Some(labels),
		RequiredPayload: payload, OptionalPayload: payload, NullablePayload: payload, EitherPayload: seampact.Some(payload),
		RequiredPlain: plain, OptionalPlain: &plain, NullablePlain: &plain, EitherPlain: seampact.Some(plain),
	}
}

func ringUnderEveryPresence() schemas.Ring {
	key := secretKey()
	keys := []schemas.Key{key}

	return schemas.Ring{
		RequiredKey: key, OptionalKey: &key, NullableKey: &key, EitherKey: seampact.Some(key),
		RequiredKeys: keys, OptionalKeys: keys, NullableKeys: &keys, EitherKeys: seampact.Some(keys),
		Rows:  [][]schemas.Key{keys},
		Holes: []*schemas.Key{nil, &key},
		Plain: schemas.Plain{Name: shownText},
	}
}

func doorUnderEveryPresence() schemas.Door {
	byKey := schemas.AccessByKeyVariant{Value: secretKey()}

	return schemas.Door{
		RequiredAccess: byKey, OptionalAccess: &byKey, NullableAccess: byKey, EitherAccess: seampact.Some[schemas.Access](byKey),
		List: []schemas.Access{byKey, nil, schemas.AccessOpenVariant{Value: schemas.Plain{Name: shownText}}},
	}
}

func agentInACycle() schemas.Agent {
	chief := schemas.Agent{Key: secretKey()}

	return schemas.Agent{Key: secretKey(), Chief: &chief, Team: schemas.Team{Agents: []schemas.Agent{chief}}}
}

// logged is the line each handler of slog writes for the value.
func logged(value any) map[string]string {
	var asText, asJSON bytes.Buffer

	slog.New(slog.NewTextHandler(&asText, nil)).Info("m", "value", value)
	slog.New(slog.NewJSONHandler(&asJSON, nil)).Info("m", "value", value)

	return map[string]string{"text handler": asText.String(), "JSON handler": asJSON.String()}
}

func TestRedaction_NoSecretIsPrintedOrLogged(t *testing.T) {
	door, ring, agent := doorUnderEveryPresence(), ringUnderEveryPresence(), agentInACycle()

	for name, value := range map[string]any{
		"a member of each type":    hiddenUnderEveryPresence(),
		"lists of sensitive texts": schemas.Codes{Codes: []string{secretText}, Rows: [][]string{{secretText}}},
		"an object in an object":   ring,
		"a pointer":                &ring,
		"two objects deep":         schemas.Safe{Ring: ring},
		"a variant":                door.RequiredAccess,
		"a pointer to a variant":   door.OptionalAccess,
		"a union in an object":     door,
		"a cycle":                  agent,
		"an optional value":        seampact.Some(agent),
	} {
		t.Run(name, func(t *testing.T) {
			outputs := logged(value)

			for _, format := range []string{"%v", "%+v", "%#v", "%d", "%s", "%q", "%x"} {
				outputs[format] = fmt.Sprintf(format, value)
				outputs["a list with "+format] = fmt.Sprintf(format, []any{value})
			}

			if value, isStringer := value.(interface {
				fmt.Stringer
				fmt.GoStringer
			}); isStringer {
				outputs["String"] = value.String()
				outputs["GoString"] = value.GoString()
			}

			for way, output := range outputs {
				if strings.Contains(output, secretText) || strings.Contains(output, strconv.FormatInt(secretCount, 10)) {
					t.Errorf("%s shows a secret: %s", way, output)
				}

				if !strings.Contains(output, "[redacted]") || strings.Contains(output, "panic") || strings.Contains(output, "PANIC") {
					t.Errorf("%s redacts nothing or fails: %s", way, output)
				}
			}
		})
	}
}

func TestRedaction_WhatIsNotSensitiveStays(t *testing.T) {
	const keyText = "Key{Name:shown SecretText:[redacted]}"

	door := schemas.Door{RequiredAccess: schemas.AccessByKeyVariant{Value: secretKey()}}

	for want, value := range map[string]fmt.Stringer{
		keyText: secretKey(),
		"AccessByKeyVariant{Value:" + keyText + "}": schemas.AccessByKeyVariant{Value: secretKey()},
		"Door{RequiredAccess:AccessByKeyVariant{Value:" + keyText + "} OptionalAccess:<nil> NullableAccess:<nil> " +
			"EitherAccess:absent List:[]}": door,
		"Agent{Key:" + keyText + " Chief:<nil> Team:Team{Agents:[]}}": schemas.Agent{Key: secretKey()},
	} {
		if got := value.String(); got != want {
			t.Errorf("got  %s\nwant %s", got, want)
		}
	}

	for want, value := range map[string]any{
		`"value":{"kind":"by_key","name":"shown","secret_text":"[redacted]"}}`: door.RequiredAccess,
		`"value":{"key":{"name":"shown","secret_text":"[redacted]"},"chief":"<nil>","team":{"agents":"[]"}}}`: schemas.Agent{
			Key: secretKey(),
		},
	} {
		if got := logged(value)["JSON handler"]; !strings.HasSuffix(got, want+"\n") {
			t.Errorf("got  %s\nwant %s", got, want)
		}
	}
}

func TestRedaction_TheJSONKeepsTheSecret(t *testing.T) {
	want := `{"kind":"by_key","name":"shown","secret_text":"s3cret"}`

	if got := written(t, schemas.AccessByKeyVariant{Value: secretKey()}); got != want {
		t.Errorf("got  %s\nwant %s", got, want)
	}
}

func TestRedaction_ATypeWithoutSecretHasNoMethod(t *testing.T) {
	for _, value := range []any{schemas.Plain{}, schemas.AccessOpenVariant{}} {
		if _, isFormatter := value.(fmt.Formatter); isFormatter {
			t.Errorf("%T is redacted without a secret", value)
		}
	}
}
