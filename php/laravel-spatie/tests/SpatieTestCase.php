<?php

declare(strict_types=1);

namespace Seampact\LaravelSpatie\Tests;

use Illuminate\Contracts\Auth\Access\Gate;
use Illuminate\Contracts\Config\Repository;
use Illuminate\Foundation\Application;
use Illuminate\Database\Migrations\Migration;
use Illuminate\Database\Schema\Blueprint;
use Illuminate\Support\Facades\Schema;
use Orchestra\Testbench\TestCase;
use Seampact\Codegen\Runtime\RequirementCall;
use Seampact\Hooks\OperationRef;
use Seampact\Hooks\Purpose;
use Seampact\Hooks\RequestView;
use Seampact\Hooks\RequirementKind;
use Seampact\Hooks\ResolvedScope;
use Seampact\Hooks\SubjectRef;
use Seampact\LaravelSpatie\SpatieDecider;
use Seampact\LaravelSpatie\SpatieDeciderOptions;
use Spatie\Permission\Models\Permission;
use Spatie\Permission\PermissionRegistrar;
use Spatie\Permission\PermissionServiceProvider;

/** A Laravel app with a real sqlite spatie schema and a user table; permission teams are on unless a test class says off. */
abstract class SpatieTestCase extends TestCase
{
    protected const TEAM_ID_COLUMN = 'team_id';

    /** @return list<class-string> */
    protected function getPackageProviders($app): array
    {
        return [PermissionServiceProvider::class];
    }

    protected function defineEnvironment($app): void
    {
        $config = $app->make(Repository::class);
        $config->set('database.default', 'testing');
        $config->set('permission.teams', $this->teamsEnabled());
        $config->set('permission.column_names.team_foreign_key', self::TEAM_ID_COLUMN);
        $config->set('cache.default', 'array');
    }

    /** Spatie keeps a team id in every permission grant when teams are on, so global permissions need them off. */
    protected function teamsEnabled(): bool
    {
        return true;
    }

    protected function setUp(): void
    {
        parent::setUp();

        Schema::create('users', static function (Blueprint $table): void {
            $table->id();
            $table->string('name');
            $table->timestamps();
        });
        $migration = include dirname(__DIR__) . '/vendor/spatie/laravel-permission/database/migrations/create_permission_tables.php.stub';
        if (!$migration instanceof Migration || !method_exists($migration, 'up')) {
            self::fail('Spatie\'s migration stub no longer is a migration with an up method.');
        }
        $migration->up();
        $this->laravel()->make(PermissionRegistrar::class)->forgetCachedPermissions();
    }

    protected function laravel(): Application
    {
        self::assertNotNull($this->app);

        return $this->app;
    }

    protected static function userNamed(string $name): TestUser
    {
        return TestUser::query()->create(['name' => $name]);
    }

    /** Gives the user the permission in one team, as a seed would. */
    protected function grant(TestUser $user, string $permission, int|string|null $team): void
    {
        $registrar = $this->laravel()->make(PermissionRegistrar::class);
        $registrar->setPermissionsTeamId($team);
        Permission::findOrCreate($permission, 'web');
        $user->givePermissionTo($permission);
        $registrar->setPermissionsTeamId(null);
        $user->unsetRelation('roles')->unsetRelation('permissions');
    }

    protected function decider(SpatieDeciderOptions $options): SpatieDecider
    {
        return new SpatieDecider(
            $this->laravel()->make(Gate::class),
            $this->laravel()->make(PermissionRegistrar::class),
            $this->laravel()->make(Repository::class),
            $options,
        );
    }

    /** @param list<ResolvedScope> $scopes */
    protected static function request(string $right, array $scopes = [], ?Purpose $purpose = null, RequirementKind $kind = RequirementKind::Right): RequirementCall
    {
        return new RequirementCall(
            $kind,
            $right,
            null,
            null,
            new SubjectRef('task', 'task-1'),
            $scopes,
            null,
            $purpose ?? new Purpose\Route(),
            new OperationRef('tasks', 'updateTask'),
            new RequestView('PATCH', '/v1/channels/7/tasks/task-1', []),
        );
    }
}
