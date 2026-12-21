<?php

declare(strict_types=1);

namespace Seampact\Codegen\Runtime;

use Symfony\Component\HttpFoundation\Request;

/**
 * The slots a format writes about the resource a body describes (ADR 0002 section 13): `$resource`, the item schema's
 * type name, `$collection`, the collection's resource type, `$id` and `$fields` (`$itemId` and `$itemFields` inside
 * `$each`), a record's id and the record without its id member, and `$self` and `$itemSelf`, the member URL of an item
 * built from its id property. `$self` is the request URL for a body that is no collection item; the generator refuses a
 * format that writes a member URL for a resource with no member route to build it from.
 */
final class ResourceIris
{
    public const SELF_SLOT = 'self';
    public const RESOURCE_SLOT = 'resource';
    public const ITEM_SELF_SLOT = 'itemSelf';
    public const COLLECTION_SLOT = 'collection';
    public const ITEM_ID_SLOT = 'itemId';
    public const ITEM_FIELDS_SLOT = 'itemFields';
    public const ID_SLOT = 'id';
    public const FIELDS_SLOT = 'fields';
    private const ITEM_SHAPE = 'item';

    private function __construct()
    {
    }

    /**
     * `$self`, `$resource`, `$collection`, and for an item `$id` and `$fields`, of a success body.
     *
     * @param array<array-key, mixed> $declared the response the body answers
     * @return array<string, mixed>
     */
    public static function successSlots(Request $request, BoundaryState $state, array $declared, string $shape, mixed $payload): array
    {
        $member = $shape === self::ITEM_SHAPE ? self::memberUrl($state, self::memberRoute($state), $payload) : null;
        $slots = [self::SELF_SLOT => $member ?? self::requestUrl($request, $state)];

        $resource = self::resourceName($state->contract, $declared);
        if ($resource !== null) {
            $slots[self::RESOURCE_SLOT] = $resource;
        }

        $collection = self::collectionName($state);
        if ($collection !== null) {
            $slots[self::COLLECTION_SLOT] = $collection;
        }

        return $shape === self::ITEM_SHAPE ? [...$slots, ...self::recordSlots($state, $payload, self::ID_SLOT, self::FIELDS_SLOT)] : $slots;
    }

    /** The resource type of the operation's collection or single (`$collection`); null for a route of no resource. */
    public static function collectionName(BoundaryState $state): ?string
    {
        return Ir::string(Ir::map($state->contract->operation($state->operationId), 'resource'), 'type');
    }

    /**
     * A record's id and the record without its id member, under the slot names given (`$id` and `$fields`, or
     * `$itemId` and `$itemFields`). A record with no id property writes none of them.
     *
     * @return array<string, mixed>
     */
    public static function recordSlots(BoundaryState $state, mixed $record, string $idSlot, string $fieldsSlot): array
    {
        $resource = Ir::map($state->contract->operation($state->operationId), 'resource');

        return self::recordSlotsOf($record, Ir::string($resource, 'idProperty') ?? Ir::string($resource, 'idParam'), $idSlot, $fieldsSlot);
    }

    /**
     * The same split for a record whose id property is `$idProperty`, a related record's own.
     *
     * @return array<string, mixed>
     */
    public static function recordSlotsOf(mixed $record, ?string $idProperty, string $idSlot, string $fieldsSlot): array
    {
        if ($idProperty === null) {
            return [];
        }

        $slots = [];
        $id = self::property($record, $idProperty);
        if ($id !== null) {
            $slots[$idSlot] = $id;
        }

        $fields = match (true) {
            $record instanceof \stdClass => (static function () use ($record, $idProperty): \stdClass {
                $without = clone $record;
                unset($without->{$idProperty});

                return $without;
            })(),
            is_array($record) => array_diff_key($record, [$idProperty => true]),
            default => null,
        };
        if ($fields !== null) {
            $slots[$fieldsSlot] = $fields;
        }

        return $slots;
    }

    /**
     * The item schema's `typeName`, else its name; null for a body that is no named schema.
     *
     * @param array<array-key, mixed> $declared
     */
    public static function resourceName(ApiContract $contract, array $declared): ?string
    {
        $schemaId = Ir::string(Ir::map($declared, 'body'), 'schema');
        if ($schemaId === null) {
            return null;
        }

        return Ir::string($contract->declaration('schemas', $schemaId), 'typeName') ?? $schemaId;
    }

    /**
     * The member URL of a record of the operation's resource: the path of the resource's member route, its id
     * placeholder written with the record's id property and the others with the request's own values. Null when the
     * record has no usable id or there is no member route.
     *
     * @param ?array{path: string, idParam: string} $route from `memberRoute`, resolved once per reply
     */
    public static function memberUrl(BoundaryState $state, ?array $route, mixed $record): ?string
    {
        $operation = $state->contract->operation($state->operationId);
        $idProperty = Ir::string(Ir::map($operation, 'resource'), 'idProperty');
        if ($idProperty === null || $route === null) {
            return null;
        }

        return self::memberUrlAt($state, $route, self::property($record, $idProperty));
    }

    /**
     * The member URL at `$route` of the record whose id is `$id`: a related record's, on its target's member path.
     * Null when the id cannot be one path segment.
     *
     * @param array{path: string, idParam: string} $route
     */
    public static function memberUrlAt(BoundaryState $state, array $route, mixed $id): ?string
    {
        if (!(is_string($id) || is_int($id))) {
            return null;
        }

        try {
            // Refuses the ids that are no one path segment; the segment itself is written with the one encoder below.
            WireValues::pathSegment($route['idParam'], $id);
            $idSegment = ResponseHeaders::encodedPathSegment((string) $id);
        } catch (\InvalidArgumentException) {
            // An id that cannot be one path segment (empty, a dot segment, not UTF-8) has no member route to name.
            return null;
        }

        return ($state->publicOrigin ?? '') . $state->contract->mount . ResponseHeaders::pathWithRequestParams($state, $route['path'], [$route['idParam'] => $idSegment]);
    }

    /** The URL the client called: its path, then its query when it sent one. */
    public static function requestUrl(Request $request, BoundaryState $state): string
    {
        $query = RawTarget::query($request);

        return ($state->publicOrigin ?? '') . WireValues::linkSafePath(RawTarget::path($request)) . ($query === '' ? '' : "?{$query}");
    }

    /**
     * The member route of the operation's resource, read once per reply.
     *
     * @return ?array{path: string, idParam: string}
     */
    public static function memberRoute(BoundaryState $state): ?array
    {
        $contract = $state->contract;
        $operation = $contract->operation($state->operationId);

        return MemberRoute::find(
            Ir::string(Ir::map($operation, 'resource'), 'type'),
            Ir::string($operation, 'path') ?? '',
            (static function () use ($contract): \Generator {
                foreach ($contract->operationIds() as $candidateId) {
                    $candidate = $contract->operation($candidateId);
                    $resource = Ir::map($candidate, 'resource');

                    yield ['type' => Ir::string($resource, 'type'), 'idParam' => Ir::string($resource, 'idParam'), 'path' => Ir::string($candidate, 'path') ?? ''];
                }
            })(),
        );
    }

    private static function property(mixed $record, string $name): mixed
    {
        return match (true) {
            $record instanceof \stdClass => $record->{$name} ?? null,
            is_array($record) => $record[$name] ?? null,
            default => null,
        };
    }
}
