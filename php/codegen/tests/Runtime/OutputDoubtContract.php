<?php

declare(strict_types=1);

namespace Seampact\Codegen\Tests\Runtime;

use Seampact\Codegen\Runtime\RuntimeVersion;

/**
 * A generated contract class whose operations each restrict `/effort` to `tasks.readEffort` in another way: on the
 * holder's `ownerId`, without subject, open to guests, after a right on `/ownerId` itself, or on a scope. `oddNames`
 * restricts members whose names a pointer escapes, `x/y` and `a~b`.
 */
final class OutputDoubtContract
{
    private const ON_OWNER = ['direction' => 'output', 'schema' => 'Task', 'pointer' => '/effort', 'right' => 'tasks.readEffort', 'subject' => ['source' => ['in' => 'holderField', 'name' => 'ownerId']]];
    private const WITHOUT_SUBJECT = ['direction' => 'output', 'schema' => 'Task', 'pointer' => '/effort', 'right' => 'tasks.readEffort'];
    private const ODD_NAMES = [
        ['pointer' => '/x~1y'] + self::WITHOUT_SUBJECT,
        ['pointer' => '/a~0b'] + self::WITHOUT_SUBJECT,
        ['pointer' => '/notes/*/x~1y'] + self::WITHOUT_SUBJECT,
    ];

    public const API = 'tasks';
    public const GENERATED_BY = RuntimeVersion::VERSION;
    public const IR = [
        'rights' => ['tasks.readEffort' => ['errors' => ['api.forbidden'], 'subject' => ['type' => ['segments' => ['Task']]]]],
        'operations' => [
            ['id' => 'onOwner', 'fieldRights' => [self::ON_OWNER]],
            ['id' => 'withoutSubject', 'fieldRights' => [self::WITHOUT_SUBJECT]],
            ['id' => 'forGuests', 'fieldRights' => [self::ON_OWNER + ['guest' => true]]],
            ['id' => 'ownerThenEffort', 'fieldRights' => [['pointer' => '/ownerId'] + self::ON_OWNER, self::ON_OWNER]],
            ['id' => 'onScope', 'fieldRights' => [['subject' => ['source' => ['in' => 'scope', 'name' => 'channel']]] + self::ON_OWNER]],
            ['id' => 'oddNames', 'fieldRights' => self::ODD_NAMES],
        ],
    ];
    public const TYPES = [];
    public const ROUTES_CLASS = SelectionRoutes::class;
    public const FRAMEWORK_ROUTES = [];
    public const FRAMEWORK_ROUTE_SCOPE = 'contract';
    public const MOUNT = '';
}
