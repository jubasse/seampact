<?php

declare(strict_types=1);

namespace Seampact\Laravel\Tests;

use Seampact\Codegen\Runtime\RuntimeVersion;

/** A generated contract class whose `schemaInvalid` role groups the issues' messages by field, as Laravel's 422 body does. */
final class FormStepsKeyedContract
{
    public const API = 'tasks';
    public const GENERATED_BY = RuntimeVersion::VERSION;
    public const IR = [
        'errors' => ['api.validation_failed' => ['http' => ['status' => 422], 'default' => 'schemaInvalid']],
        'operations' => [[
            'id' => 'createTask',
            'errors' => [[
                'code' => 'api.validation_failed',
                'roles' => [['role' => 'schemaInvalid', 'params' => ['kind' => 'object', 'members' => [
                    ['name' => ['kind' => 'text', 'text' => 'errors'], 'value' => [
                        'kind' => 'group',
                        'of' => 'issues',
                        'by' => ['kind' => 'slot', 'slot' => 'item', 'path' => ['field']],
                        'as' => ['kind' => 'slot', 'slot' => 'item', 'path' => ['message']],
                    ]],
                ]]]],
            ]],
        ]],
    ];
    public const TYPES = [];
    public const ROUTES_CLASS = FormStepsRoutes::class;
    public const FRAMEWORK_ROUTES = [];
    public const FRAMEWORK_ROUTE_SCOPE = 'contract';
    public const MOUNT = '';
}
