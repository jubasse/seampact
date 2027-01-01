<?php

declare(strict_types=1);

namespace Seampact\Codegen\Tests\Runtime;

use Seampact\Codegen\Runtime\RuntimeVersion;
use Seampact\Codegen\Tests\Support\VersionedNotesRoutes;

/** A generated contract class of two cached reads: one leaves a reply member out by right, the other asks on input only. */
final class VersionTagRightsContract
{
    public const API = 'tasks';
    public const GENERATED_BY = RuntimeVersion::VERSION;
    private const OPAQUE = ['kind' => 'opaque', 'reason' => 'a task'];
    public const IR = [
        'operations' => [
            [
                'id' => 'getTask', 'method' => 'get', 'path' => '/v1/tasks/1',
                'responses' => [['status' => 200, 'shape' => 'item', 'body' => self::OPAQUE]],
                'fieldRights' => [['direction' => 'output', 'schema' => 'Task', 'pointer' => '/effort', 'right' => 'tasks.readEffort']],
                'cache' => ['etag' => true, 'perCallerKind' => []],
            ],
            [
                'id' => 'getLabel', 'method' => 'get', 'path' => '/v1/labels/1',
                'responses' => [['status' => 200, 'shape' => 'item', 'body' => self::OPAQUE]],
                'fieldRights' => [['direction' => 'input', 'schema' => 'Label', 'pointer' => '/color', 'right' => 'labels.paint']],
                'cache' => ['etag' => true, 'perCallerKind' => []],
            ],
        ],
    ];
    public const TYPES = ['operations' => []];
    public const ROUTES_CLASS = VersionedNotesRoutes::class;
    public const FRAMEWORK_ROUTES = [];
    public const FRAMEWORK_ROUTE_SCOPE = 'contract';
    public const MOUNT = '';
}
