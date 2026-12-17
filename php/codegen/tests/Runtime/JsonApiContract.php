<?php

declare(strict_types=1);

namespace Seampact\Codegen\Tests\Runtime;

use Seampact\Codegen\Runtime\RuntimeVersion;

/**
 * A generated contract class of the JSON:API pack: a tasks list paged with `page[number]` and `page[size]`, a task
 * item, and bodies that write the record slots `$collection`, `$id`, `$fields`, `$itemId` and `$itemFields`.
 */
final class JsonApiContract
{
    public const API = 'tasks';
    public const GENERATED_BY = RuntimeVersion::VERSION;
    public const IR = [
        'api' => ['id' => 'tasks', 'wire' => ['urls' => 'relative']],
        'operations' => [
            ['id' => 'listTasks', 'path' => '/v1/tasks', 'resource' => ['type' => 'tasks', 'idProperty' => 'taskId'], 'paging' => ['style' => 'jsonapiPages', 'defaultLimit' => 2, 'maxLimit' => 100, 'overLimit' => 'clamp']],
            ['id' => 'getTask', 'path' => '/v1/tasks/{taskId}', 'resource' => ['type' => 'tasks', 'idParam' => 'taskId', 'idProperty' => 'taskId']],
            ['id' => 'getHealth', 'path' => '/v1/health'],
        ],
        'formats' => [
            'jsonapi' => [
                'success' => [
                    'item' => [
                        'body' => [
                            'kind' => 'object',
                            'members' => [
                                [
                                    'name' => ['kind' => 'text', 'text' => 'data'],
                                    'value' => [
                                        'kind' => 'object',
                                        'members' => [
                                            ['name' => ['kind' => 'text', 'text' => 'type'], 'value' => ['kind' => 'slot', 'slot' => 'collection', 'path' => []]],
                                            ['name' => ['kind' => 'text', 'text' => 'id'], 'value' => ['kind' => 'text', 'parts' => [['kind' => 'slot', 'slot' => 'id', 'path' => []]]]],
                                            ['name' => ['kind' => 'text', 'text' => 'attributes'], 'value' => ['kind' => 'slot', 'slot' => 'fields', 'path' => []]],
                                            ['name' => ['kind' => 'text', 'text' => 'links'], 'value' => ['kind' => 'object', 'members' => [['name' => ['kind' => 'text', 'text' => 'self'], 'value' => ['kind' => 'slot', 'slot' => 'self', 'path' => []]]]]],
                                        ],
                                    ],
                                ],
                            ],
                        ],
                    ],
                ],
            ],
        ],
        'pagings' => [
            'jsonapiPages' => [
                'id' => 'jsonapiPages',
                'position' => 'page',
                'absent' => 'omit',
                'request' => [
                    ['role' => 'page', 'in' => 'query', 'name' => 'page[number]', 'base' => 1],
                    ['role' => 'limit', 'in' => 'query', 'name' => 'page[size]'],
                ],
                'response' => [
                    'body' => [
                        'kind' => 'object',
                        'members' => [
                            [
                                'name' => ['kind' => 'text', 'text' => 'data'],
                                'value' => [
                                    'kind' => 'each',
                                    'of' => 'items',
                                    'as' => [
                                        'kind' => 'object',
                                        'members' => [
                                            ['name' => ['kind' => 'text', 'text' => 'type'], 'value' => ['kind' => 'slot', 'slot' => 'collection', 'path' => []]],
                                            ['name' => ['kind' => 'text', 'text' => 'id'], 'value' => ['kind' => 'text', 'parts' => [['kind' => 'slot', 'slot' => 'itemId', 'path' => []]]]],
                                            ['name' => ['kind' => 'text', 'text' => 'attributes'], 'value' => ['kind' => 'slot', 'slot' => 'itemFields', 'path' => []]],
                                            ['name' => ['kind' => 'text', 'text' => 'links'], 'value' => ['kind' => 'object', 'members' => [['name' => ['kind' => 'text', 'text' => 'self'], 'value' => ['kind' => 'slot', 'slot' => 'itemSelf', 'path' => []]]]]],
                                        ],
                                    ],
                                ],
                            ],
                            [
                                'name' => ['kind' => 'text', 'text' => 'links'],
                                'value' => [
                                    'kind' => 'object',
                                    'members' => [
                                        ['name' => ['kind' => 'text', 'text' => 'next'], 'value' => ['kind' => 'slot', 'slot' => 'next', 'path' => []]],
                                        ['name' => ['kind' => 'text', 'text' => 'prev'], 'value' => ['kind' => 'slot', 'slot' => 'previous', 'path' => []]],
                                        ['name' => ['kind' => 'text', 'text' => 'last'], 'value' => ['kind' => 'slot', 'slot' => 'last', 'path' => []]],
                                    ],
                                ],
                            ],
                        ],
                    ],
                    'meta' => [],
                    'headers' => [],
                    'links' => [],
                ],
                'handlerResult' => ['total'],
            ],
        ],
    ];
    public const TYPES = [];
    public const ROUTES_CLASS = SelectionRoutes::class;
    public const FRAMEWORK_ROUTES = [];
    public const FRAMEWORK_ROUTE_SCOPE = 'contract';
    public const MOUNT = '';
}
