<?php

declare(strict_types=1);

namespace Seampact\Codegen\Runtime;

use Seampact\Hooks\Field;

/**
 * Turns the decoded wire tree into the generated PHP values and back, by the IR's type uses and the classes the
 * generator wrote for each schema and enum: objects as their readonly classes, maps as arrays under their keys, enums
 * as backed enums, `date-time` as `DateTimeImmutable` with the offset it was sent with, a member both optional and
 * nullable as `Field`.
 */
final class WireCodec
{
    private const DATE_TIME = 'date-time';
    private const DATE_TIME_SECONDS = 'Y-m-d\TH:i:s';
    private const DATE_TIME_MICROSECONDS = 'u';
    private const DATE_TIME_OFFSET = 'P';
    private const SECONDS_PER_MINUTE = 60;
    private const OPAQUE = 'opaque';
    private const MAP = 'map';
    private const RESOURCE_RECORD_METHOD = 'seampactRecord';

    private function __construct()
    {
    }

    /** A value the step 6 rules accepted, as its generated PHP type. */
    public static function decode(ApiContract $contract, mixed $type, mixed $value): mixed
    {
        if ($value === null) {
            return null;
        }

        return match (Ir::string($type, 'kind')) {
            'scalar' => self::decodeScalar($type, $value),
            'enum' => self::enumClass($contract, Ir::string($type, 'enum') ?? '')::from(is_int($value) ? $value : (is_string($value) ? $value : '')),
            'ref' => self::decodeRef($contract, Ir::string($type, 'schema') ?? '', $value),
            'array' => array_map(static fn (mixed $item): mixed => self::decode($contract, Ir::map($type, 'items'), $item), is_array($value) ? array_values($value) : []),
            // An opaque value is handed over as the JSON decode wrote it, objects as `stdClass`.
            self::OPAQUE => $value,
            default => throw new \LogicException('seampact: the type kind ' . var_export(Ir::string($type, 'kind'), true) . ' is not one the boundary decodes.'),
        };
    }

    /**
     * Named constructor arguments of a generated class from wire members: `$members` maps each wire name to its PHP
     * property, `$declared` lists the IR members with their type, optional and nullable flags.
     *
     * @param array<array-key, mixed> $members
     * @param list<array<array-key, mixed>> $declared
     * @return array<string, mixed>
     */
    public static function arguments(ApiContract $contract, array $members, array $declared, \stdClass $values): array
    {
        $present = get_object_vars($values);
        $arguments = [];
        foreach ($declared as $member) {
            $wireName = Ir::string($member, 'name') ?? '';
            $property = Ir::string($members, $wireName);
            if ($property === null) {
                continue;
            }

            $sent = array_key_exists($wireName, $present);
            $value = $sent ? self::decode($contract, $member['type'] ?? null, $present[$wireName]) : null;
            $arguments[$property] = Ir::true($member, 'optional') && Ir::true($member, 'nullable')
                ? (!$sent ? Field::absent() : ($value === null ? Field::ofNull() : Field::of($value)))
                : $value;
        }

        return $arguments;
    }

    /**
     * RFC 3339 with the fraction the value holds, without trailing zeros (ADR 0003 section 8). An offset with seconds
     * has no RFC 3339 form, so such a value is written in UTC.
     */
    public static function dateTimeText(\DateTimeInterface $value): string
    {
        if ($value->getOffset() % self::SECONDS_PER_MINUTE !== 0) {
            $value = \DateTimeImmutable::createFromInterface($value)->setTimezone(new \DateTimeZone('UTC'));
        }

        $fraction = rtrim($value->format(self::DATE_TIME_MICROSECONDS), '0');

        return $value->format(self::DATE_TIME_SECONDS)
            . ($fraction === '' ? '' : '.' . $fraction)
            . $value->format(self::DATE_TIME_OFFSET);
    }

    /**
     * A generated PHP value as the wire writes it: objects and maps as `stdClass`, lists as arrays. An opaque value is typed
     * `mixed`, so its `null` is checked here: it is written only where the contract makes the value nullable.
     */
    public static function encode(ApiContract $contract, mixed $type, mixed $value): mixed
    {
        if ($value === null) {
            if (Ir::string($type, 'kind') === self::OPAQUE && !Ir::true($type, 'nullable')) {
                throw new BoundaryFailure(new \LogicException("seampact: the handler wrote null for an opaque value the contract does not make nullable; return a JSON value, or declare it 'nullable: true'."));
            }

            return null;
        }

        return match (Ir::string($type, 'kind')) {
            'scalar' => $value instanceof \DateTimeInterface ? self::dateTimeText($value) : $value,
            'enum' => $value instanceof \BackedEnum ? $value->value : $value,
            'ref' => self::encodeRef($contract, Ir::string($type, 'schema') ?? '', $value),
            'array' => array_map(static fn (mixed $item): mixed => self::encode($contract, Ir::map($type, 'items'), $item), is_array($value) ? array_values($value) : []),
            self::OPAQUE => $value,
            default => throw new \LogicException('seampact: the type kind ' . var_export(Ir::string($type, 'kind'), true) . ' is not one the boundary encodes.'),
        };
    }

    /**
     * A response body as the wire writes it: a table's values keyed as the handler keyed them.
     *
     * @param array<array-key, mixed> $response
     */
    public static function encodeBody(ApiContract $contract, array $response, mixed $body): mixed
    {
        $shape = Ir::string($response, 'shape');
        if ($shape === 'list' || $shape === 'page') {
            return array_map(static fn (mixed $item): mixed => self::encode($contract, $response['body'] ?? null, $item), is_array($body) ? array_values($body) : []);
        }
        if ($shape !== 'table') {
            return self::encode($contract, $response['body'] ?? null, $body);
        }

        return self::encodeKeyed($contract, $response['body'] ?? null, is_array($body) ? $body : []);
    }

    private static function encodeRef(ApiContract $contract, string $schemaId, mixed $value): mixed
    {
        $schema = $contract->declaration('schemas', $schemaId);
        if (Ir::string($schema, 'kind') !== self::MAP) {
            return is_object($value) ? self::encodeObject($contract, $schemaId, $value) : $value;
        }
        if (!is_array($value)) {
            throw new BoundaryFailure(new \LogicException('seampact: the handler wrote ' . get_debug_type($value) . " for the map '{$schemaId}'; return an array keyed as the map."));
        }

        return self::encodeKeyed($contract, Ir::map($schema, 'values'), $value);
    }

    /**
     * The values of a table or a map, under their keys, as an `stdClass`: an empty one is written `{}`, and keys such
     * as "0" stay object keys.
     *
     * @param array<array-key, mixed> $values
     */
    private static function encodeKeyed(ApiContract $contract, mixed $type, array $values): \stdClass
    {
        $keyed = new \stdClass();
        foreach ($values as $key => $value) {
            $keyed->{(string) $key} = self::encode($contract, $type, $value);
        }

        return $keyed;
    }

    private static function decodeScalar(mixed $type, mixed $value): mixed
    {
        return match (true) {
            Ir::string($type, 'format') === self::DATE_TIME && is_string($value) => new \DateTimeImmutable($value),
            Ir::string($type, 'type') === 'integer' && is_float($value) => (int) $value,
            Ir::string($type, 'type') === 'number' && is_int($value) => (float) $value,
            default => $value,
        };
    }

    private static function decodeRef(ApiContract $contract, string $schemaId, mixed $value): mixed
    {
        $schema = $contract->declaration('schemas', $schemaId);
        if (Ir::string($schema, 'kind') !== self::MAP) {
            return self::decodeObject($contract, $schemaId, $value);
        }

        $values = Ir::map($schema, 'values');

        // `array_map` over one array keeps its keys.
        return array_map(static fn (mixed $item): mixed => self::decode($contract, $values, $item), $value instanceof \stdClass ? get_object_vars($value) : []);
    }

    private static function decodeObject(ApiContract $contract, string $schemaId, mixed $value): object
    {
        [$class, $members] = self::schemaClass($contract, $schemaId);
        $declared = Ir::maps($contract->declaration('schemas', $schemaId), 'properties');

        return new $class(...self::arguments($contract, $members, $declared, $value instanceof \stdClass ? $value : new \stdClass()));
    }

    private static function encodeObject(ApiContract $contract, string $schemaId, object $value): \stdClass
    {
        [, $members] = self::schemaClass($contract, $schemaId);
        $properties = get_object_vars($value);
        $resourceRecord = self::resourceRecord($value);
        $encoded = new \stdClass();
        foreach (Ir::maps($contract->declaration('schemas', $schemaId), 'properties') as $member) {
            $wireName = Ir::string($member, 'name') ?? '';
            $property = Ir::string($members, $wireName);
            $held = $resourceRecord !== null ? ($resourceRecord[$wireName] ?? null) : ($property === null ? null : ($properties[$property] ?? null));
            // A resource gives a null it holds (an empty to-one) as a present key, the null a plain record's `Field` holds.
            $resourceNull = $resourceRecord !== null && array_key_exists($wireName, $resourceRecord) && $held === null && Ir::true($member, 'nullable');
            if ($held instanceof Field) {
                if ($held->isAbsent()) {
                    continue;
                }
                $held = $held->isNull() ? null : $held->value();
            } elseif ($held === null && Ir::true($member, 'optional') && !$resourceNull) {
                continue;
            }
            $encoded->{$wireName} = $held === null && Ir::true($member, 'nullable') ? null : self::encode($contract, $member['type'] ?? null, $held);
        }

        return $encoded;
    }

    /**
     * The record an app resource holds, by wire name, when the handler answers one in place of the generated class: a
     * generated resource base class gives it through `seampactRecord()`, so the wire is the one a plain record writes.
     *
     * @return ?array<array-key, mixed>
     */
    private static function resourceRecord(object $value): ?array
    {
        if (!method_exists($value, self::RESOURCE_RECORD_METHOD)) {
            return null;
        }

        $record = $value->{self::RESOURCE_RECORD_METHOD}();

        return is_array($record)
            ? $record
            : throw new BoundaryFailure(new \LogicException('seampact: ' . $value::class . '::' . self::RESOURCE_RECORD_METHOD . '() returned ' . get_debug_type($record) . ', not the record by wire name; regenerate the resource class.'));
    }

    /** @return array{class-string, array<array-key, mixed>} */
    private static function schemaClass(ApiContract $contract, string $schemaId): array
    {
        $entry = Ir::map(Ir::map($contract->types, 'schemas'), $schemaId);
        $class = Ir::string($entry, 'class');
        if ($class === null || !class_exists($class)) {
            throw new \LogicException("seampact: no generated class for the schema '{$schemaId}'; regenerate the api.");
        }

        return [$class, Ir::map($entry, 'members')];
    }

    /** @return class-string<\BackedEnum> */
    private static function enumClass(ApiContract $contract, string $enumId): string
    {
        $class = Ir::string(Ir::map($contract->types, 'enums'), $enumId);
        if ($class === null || !is_subclass_of($class, \BackedEnum::class)) {
            throw new \LogicException("seampact: no generated enum for '{$enumId}'; regenerate the api.");
        }

        return $class;
    }
}
