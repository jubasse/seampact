<?php

declare(strict_types=1);

namespace Seampact\Codegen\Tests\Runtime;

use Seampact\Codegen\Runtime\RuntimeVersion;

/**
 * A generated contract class whose `Board` holds map schemas: of objects, of maps, of lists and of dates, and lists of
 * maps. Its operation `board` restricts the member `x/y` of each `Part` below the map `byName` and the map of lists
 * `lists` to `parts.see` on the part's id.
 */
final class MapsContract
{
    private const PART = ['kind' => 'ref', 'schema' => 'Part'];
    private const DATE_TIME = ['kind' => 'scalar', 'type' => 'string', 'format' => 'date-time', 'nullable' => true];
    private const ON_PART = ['direction' => 'output', 'schema' => 'Board', 'right' => 'parts.see', 'subject' => ['source' => ['in' => 'holderField', 'name' => 'partId']]];

    public const API = 'maps';
    public const GENERATED_BY = RuntimeVersion::VERSION;
    public const IR = [
        'rights' => ['parts.see' => ['errors' => ['api.forbidden'], 'subject' => ['type' => ['segments' => ['Part']]]]],
        'schemas' => [
            'Board' => ['kind' => 'object', 'properties' => [
                ['name' => 'byName', 'type' => ['kind' => 'ref', 'schema' => 'Parts']],
                ['name' => 'grid', 'type' => ['kind' => 'ref', 'schema' => 'Grid'], 'optional' => true],
                ['name' => 'dates', 'type' => ['kind' => 'ref', 'schema' => 'Dates'], 'optional' => true],
                ['name' => 'lists', 'type' => ['kind' => 'ref', 'schema' => 'Lists'], 'optional' => true],
                ['name' => 'listOfMaps', 'type' => ['kind' => 'array', 'items' => ['kind' => 'ref', 'schema' => 'Parts']], 'optional' => true],
            ]],
            'Part' => ['kind' => 'object', 'properties' => [
                ['name' => 'partId', 'type' => ['kind' => 'scalar', 'type' => 'string']],
                ['name' => 'x/y', 'type' => ['kind' => 'scalar', 'type' => 'integer'], 'optional' => true],
            ]],
            'Parts' => ['kind' => 'map', 'values' => self::PART],
            'Grid' => ['kind' => 'map', 'values' => ['kind' => 'ref', 'schema' => 'Parts']],
            'Dates' => ['kind' => 'map', 'values' => self::DATE_TIME],
            'Lists' => ['kind' => 'map', 'values' => ['kind' => 'array', 'items' => self::PART]],
        ],
        'operations' => [
            ['id' => 'board', 'fieldRights' => [
                ['pointer' => '/byName/*/x~1y'] + self::ON_PART,
                ['pointer' => '/lists/*/*/x~1y'] + self::ON_PART,
            ]],
        ],
    ];
    public const TYPES = [
        'schemas' => [
            'Board' => ['class' => MapsBoard::class, 'members' => ['byName' => 'byName', 'grid' => 'grid', 'dates' => 'dates', 'lists' => 'lists', 'listOfMaps' => 'listOfMaps']],
            'Part' => ['class' => MapsPart::class, 'members' => ['partId' => 'partId', 'x/y' => 'xY']],
        ],
    ];
    public const ROUTES_CLASS = SelectionRoutes::class;
    public const FRAMEWORK_ROUTES = [];
    public const FRAMEWORK_ROUTE_SCOPE = 'contract';
    public const MOUNT = '';
}
