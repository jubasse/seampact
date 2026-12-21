<?php

declare(strict_types=1);

namespace Seampact\Codegen\Tests\Runtime;

use Seampact\Codegen\Runtime\RuntimeVersion;

/**
 * A generated contract class of the JSON:API pack with relationships, trimmed from the notes fixture: a note has a
 * to-one `mainTag` and a to-many `tags` to the `tags` collection and a to-one `parent` note, and a tag has a to-many
 * `notes` back. The note
 * item and page derive the `include` parameter; `createNote`, of the same format, derives none; `health` is bare.
 */
final class NotesRelationshipsContract
{
    public const API = 'notes';
    public const GENERATED_BY = RuntimeVersion::VERSION;
    private const STRING = ['kind' => 'scalar', 'type' => 'string'];
    private const TAG_TARGET = ['type' => 'tags', 'idParam' => 'tagId', 'idProperty' => 'tagId', 'item' => ['kind' => 'ref', 'schema' => 'Tag'], 'memberPath' => '/v1/tags/{tagId}'];
    private const NOTE_RELATIONSHIPS = [
        ['name' => 'mainTag', 'field' => 'mainTag', 'many' => false, 'target' => self::TAG_TARGET],
        ['name' => 'parent', 'field' => 'parent', 'many' => false, 'target' => self::NOTE_TARGET],
        ['name' => 'tags', 'field' => 'tags', 'many' => true, 'target' => self::TAG_TARGET],
    ];
    private const NOTE_TARGET = ['type' => 'notes', 'idParam' => 'noteId', 'idProperty' => 'noteId', 'item' => ['kind' => 'ref', 'schema' => 'Note'], 'memberPath' => '/v1/notes/{noteId}'];
    private const TAG_RELATIONSHIPS = [['name' => 'notes', 'field' => 'notes', 'many' => true, 'target' => self::NOTE_TARGET]];
    private const INCLUDE_PARAM = ['name' => 'include', 'type' => ['kind' => 'array', 'items' => self::STRING], 'wire' => ['kind' => 'list', 'style' => 'form', 'explode' => false]];
    private const INVALID = [['code' => 'api.schema_invalid', 'roles' => [['role' => 'schemaInvalid', 'params' => ['kind' => 'object', 'members' => [['name' => ['kind' => 'text', 'text' => 'issues'], 'value' => ['kind' => 'slot', 'slot' => 'issues', 'path' => []]]]]]]]];
    private const NOTE_BODY = ['kind' => 'ref', 'schema' => 'Note'];
    private const LINKS_SELF = ['name' => ['kind' => 'text', 'text' => 'links'], 'value' => ['kind' => 'object', 'members' => [['name' => ['kind' => 'text', 'text' => 'self'], 'value' => ['kind' => 'slot', 'slot' => 'itemSelf', 'path' => []]]]]];
    private const INCLUDED = [
        'name' => ['kind' => 'text', 'text' => 'included'],
        'value' => ['kind' => 'each', 'of' => 'included', 'as' => ['kind' => 'object', 'members' => [
            ['name' => ['kind' => 'text', 'text' => 'type'], 'value' => ['kind' => 'slot', 'slot' => 'itemCollection', 'path' => []]],
            ['name' => ['kind' => 'text', 'text' => 'id'], 'value' => ['kind' => 'text', 'parts' => [['kind' => 'slot', 'slot' => 'itemId', 'path' => []]]]],
            ['name' => ['kind' => 'text', 'text' => 'attributes'], 'value' => ['kind' => 'slot', 'slot' => 'itemFields', 'path' => []]],
            ['name' => ['kind' => 'text', 'text' => 'relationships'], 'value' => ['kind' => 'slot', 'slot' => 'itemRelationships', 'path' => []]],
            self::LINKS_SELF,
        ]]],
    ];
    public const IR = [
        'api' => ['id' => 'notes', 'wire' => ['urls' => 'relative']],
        'errors' => ['api.schema_invalid' => ['http' => ['status' => 400], 'default' => 'schemaInvalid']],
        'formats' => [
            'bare' => ['absent' => 'omit', 'success' => ['item' => ['body' => ['kind' => 'slot', 'slot' => 'payload', 'path' => []]]]],
            'jsonapi' => [
                'absent' => 'omit',
                'request' => ['include' => ['in' => 'query', 'name' => 'include', 'style' => 'comma']],
                'identifier' => ['kind' => 'object', 'members' => [
                    ['name' => ['kind' => 'text', 'text' => 'type'], 'value' => ['kind' => 'slot', 'slot' => 'collection', 'path' => []]],
                    ['name' => ['kind' => 'text', 'text' => 'id'], 'value' => ['kind' => 'text', 'parts' => [['kind' => 'slot', 'slot' => 'id', 'path' => []]]]],
                    ['name' => ['kind' => 'text', 'text' => 'meta'], 'value' => ['kind' => 'slot', 'slot' => 'fields', 'path' => []]],
                    ['name' => ['kind' => 'text', 'text' => 'self'], 'value' => ['kind' => 'slot', 'slot' => 'self', 'path' => []]],
                ]],
                'relationship' => ['kind' => 'object', 'members' => [['name' => ['kind' => 'text', 'text' => 'data'], 'value' => ['kind' => 'slot', 'slot' => 'linkage', 'path' => []]]]],
                'success' => [
                    'item' => ['body' => ['kind' => 'object', 'members' => [
                        ['name' => ['kind' => 'text', 'text' => 'data'], 'value' => ['kind' => 'object', 'members' => [
                            ['name' => ['kind' => 'text', 'text' => 'type'], 'value' => ['kind' => 'slot', 'slot' => 'collection', 'path' => []]],
                            ['name' => ['kind' => 'text', 'text' => 'id'], 'value' => ['kind' => 'text', 'parts' => [['kind' => 'slot', 'slot' => 'id', 'path' => []]]]],
                            ['name' => ['kind' => 'text', 'text' => 'attributes'], 'value' => ['kind' => 'slot', 'slot' => 'fields', 'path' => []]],
                            ['name' => ['kind' => 'text', 'text' => 'relationships'], 'value' => ['kind' => 'slot', 'slot' => 'relationships', 'path' => []]],
                        ]]],
                        self::INCLUDED,
                    ]]],
                    'page' => ['body' => ['kind' => 'slot', 'slot' => 'items', 'path' => []]],
                ],
            ],
        ],
        'pagings' => [
            'jsonapiPages' => [
                'id' => 'jsonapiPages',
                'position' => 'page',
                'absent' => 'omit',
                'request' => [['role' => 'page', 'in' => 'query', 'name' => 'page[number]', 'base' => 1], ['role' => 'limit', 'in' => 'query', 'name' => 'page[size]']],
                'response' => [
                    'body' => ['kind' => 'object', 'members' => [
                        ['name' => ['kind' => 'text', 'text' => 'data'], 'value' => ['kind' => 'each', 'of' => 'items', 'as' => ['kind' => 'object', 'members' => [
                            ['name' => ['kind' => 'text', 'text' => 'type'], 'value' => ['kind' => 'slot', 'slot' => 'itemCollection', 'path' => []]],
                            ['name' => ['kind' => 'text', 'text' => 'id'], 'value' => ['kind' => 'text', 'parts' => [['kind' => 'slot', 'slot' => 'itemId', 'path' => []]]]],
                            ['name' => ['kind' => 'text', 'text' => 'attributes'], 'value' => ['kind' => 'slot', 'slot' => 'itemFields', 'path' => []]],
                            ['name' => ['kind' => 'text', 'text' => 'relationships'], 'value' => ['kind' => 'slot', 'slot' => 'itemRelationships', 'path' => []]],
                            self::LINKS_SELF,
                        ]]]],
                        self::INCLUDED,
                    ]],
                    'meta' => [],
                    'headers' => [],
                    'links' => [],
                ],
                'handlerResult' => ['total'],
            ],
        ],
        'schemas' => [
            'Note' => ['properties' => [
                ['name' => 'noteId', 'type' => self::STRING],
                ['name' => 'title', 'type' => self::STRING],
                ['name' => 'tags', 'optional' => true, 'type' => ['kind' => 'array', 'items' => ['kind' => 'ref', 'schema' => 'Tag']]],
                ['name' => 'mainTag', 'optional' => true, 'nullable' => true, 'type' => ['kind' => 'ref', 'schema' => 'Tag']],
                ['name' => 'parent', 'optional' => true, 'nullable' => true, 'type' => ['kind' => 'ref', 'schema' => 'Note']],
            ]],
            'Tag' => ['properties' => [
                ['name' => 'tagId', 'type' => self::STRING],
                ['name' => 'label', 'type' => self::STRING],
                ['name' => 'notes', 'optional' => true, 'type' => ['kind' => 'array', 'items' => ['kind' => 'ref', 'schema' => 'Note']]],
            ]],
        ],
        'operations' => [
            [
                'id' => 'getNote', 'method' => 'get', 'path' => '/v1/notes/{noteId}', 'format' => 'jsonapi',
                'resource' => ['type' => 'notes', 'idParam' => 'noteId', 'idProperty' => 'noteId', 'relationships' => self::NOTE_RELATIONSHIPS],
                'include' => ['param' => 'include'],
                'params' => ['path' => [['name' => 'noteId', 'required' => true, 'type' => self::STRING]], 'query' => [self::INCLUDE_PARAM], 'header' => []],
                'responses' => [['status' => 200, 'shape' => 'item', 'body' => self::NOTE_BODY]],
                'errors' => self::INVALID,
            ],
            [
                'id' => 'listNotes', 'method' => 'get', 'path' => '/v1/notes', 'format' => 'jsonapi',
                'resource' => ['type' => 'notes', 'idProperty' => 'noteId', 'relationships' => self::NOTE_RELATIONSHIPS],
                'include' => ['param' => 'include'],
                'paging' => ['style' => 'jsonapiPages', 'defaultLimit' => 10, 'maxLimit' => 100, 'overLimit' => 'clamp'],
                'params' => ['path' => [], 'query' => [self::INCLUDE_PARAM], 'header' => []],
                'responses' => [['status' => 200, 'shape' => 'page', 'body' => self::NOTE_BODY]],
                'errors' => self::INVALID,
            ],
            [
                'id' => 'createNote', 'method' => 'post', 'path' => '/v1/notes', 'format' => 'jsonapi',
                'resource' => ['type' => 'notes', 'idProperty' => 'noteId', 'relationships' => self::NOTE_RELATIONSHIPS],
                'params' => ['path' => [], 'query' => [], 'header' => []],
                'responses' => [['status' => 201, 'shape' => 'item', 'body' => self::NOTE_BODY]],
                'errors' => self::INVALID,
            ],
            [
                'id' => 'getTag', 'method' => 'get', 'path' => '/v1/tags/{tagId}', 'format' => 'jsonapi',
                'resource' => ['type' => 'tags', 'idParam' => 'tagId', 'idProperty' => 'tagId', 'relationships' => self::TAG_RELATIONSHIPS],
                'params' => ['path' => [['name' => 'tagId', 'required' => true, 'type' => self::STRING]], 'query' => [], 'header' => []],
                'responses' => [['status' => 200, 'shape' => 'item', 'body' => ['kind' => 'ref', 'schema' => 'Tag']]],
                'errors' => self::INVALID,
            ],
            [
                'id' => 'health', 'method' => 'get', 'path' => '/v1/health', 'format' => 'bare',
                'params' => ['path' => [], 'query' => [], 'header' => []],
                'responses' => [['status' => 200, 'shape' => 'item', 'body' => self::STRING]],
                'errors' => self::INVALID,
            ],
        ],
    ];
    public const TYPES = [
        'schemas' => [
            'Note' => ['class' => RelationshipsNote::class, 'members' => ['noteId' => 'noteId', 'title' => 'title', 'tags' => 'tags', 'mainTag' => 'mainTag', 'parent' => 'parent']],
            'Tag' => ['class' => RelationshipsTag::class, 'members' => ['tagId' => 'tagId', 'label' => 'label', 'notes' => 'notes']],
        ],
        'operations' => [
            'getNote' => ['responses' => [200 => NoteReply::class]],
            'listNotes' => ['responses' => [200 => NotePageReply::class]],
        ],
    ];
    public const ROUTES_CLASS = SelectionRoutes::class;
    public const FRAMEWORK_ROUTES = [];
    public const FRAMEWORK_ROUTE_SCOPE = 'contract';
    public const MOUNT = '';
}
