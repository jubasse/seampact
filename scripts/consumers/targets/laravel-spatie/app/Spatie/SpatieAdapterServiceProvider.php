<?php

declare(strict_types=1);

namespace App\Spatie;

use App\Generated\Tasks\Laravel\TasksSeampactServiceProvider;
use Illuminate\Contracts\Auth\Access\Gate;
use Illuminate\Contracts\Config\Repository;
use Illuminate\Support\Facades\Route;
use Illuminate\Support\ServiceProvider;
use Seampact\LaravelSpatie\SpatieDecider;
use Seampact\LaravelSpatie\SpatieDeciderOptions;
use Spatie\Permission\PermissionRegistrar;
use Spatie\Permission\PermissionServiceProvider;

/**
 * With `SEAMPACT_SPATIE_ADAPTER=on`, answers the tasks api's rights with the spatie adapter on a sqlite file, the
 * `channel` scope as the permission team, and registers it before the suite's doubles so it wins the rights it names.
 * The control routes of the seed and the probe exist whatever the variable says, since the route cache is built once.
 */
final class SpatieAdapterServiceProvider extends ServiceProvider
{
    private const ADAPTER_VARIABLE = 'SEAMPACT_SPATIE_ADAPTER';
    private const DATABASE_FILE = 'spatie.sqlite';
    private const TEAM_SCOPE = 'channel';
    private const RIGHTS = ['tasks.read', 'tasks.update', 'tasks.seeEffort'];

    public function register(): void
    {
        if (getenv(self::ADAPTER_VARIABLE) !== 'on') {
            return;
        }

        $this->app->register(PermissionServiceProvider::class);
        $config = $this->app->make(Repository::class);
        $config->set('database.default', 'sqlite');
        $config->set('database.connections.sqlite', ['driver' => 'sqlite', 'database' => storage_path(self::DATABASE_FILE), 'foreign_key_constraints' => true]);
        $config->set('permission.teams', true);
        $config->set('permission.cache.store', 'array');

        $this->app->singleton(SpatieDecider::class, static fn ($app): SpatieDecider => new SpatieDecider(
            $app->make(Gate::class),
            $app->make(PermissionRegistrar::class),
            $app->make(Repository::class),
            new SpatieDeciderOptions(self::RIGHTS, $app->make(PrincipalUsers::class)->userFor(...), teamScope: self::TEAM_SCOPE),
        ));
        $this->app->tag([SpatieDecider::class], TasksSeampactServiceProvider::DECIDERS_TAG);
    }

    public function boot(): void
    {
        Route::put('/__seampact/spatie/seed', [SpatieControlController::class, 'seed']);
        Route::get('/__seampact/spatie/stale-relations', [SpatieControlController::class, 'staleRelations']);
    }
}
