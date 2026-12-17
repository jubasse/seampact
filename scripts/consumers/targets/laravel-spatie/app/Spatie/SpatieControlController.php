<?php

declare(strict_types=1);

namespace App\Spatie;

use App\Generated\Tasks\Laravel\UserPrincipal;
use App\Models\User;
use Illuminate\Auth\Access\AuthorizationException;
use Illuminate\Contracts\Auth\Access\Gate;
use Illuminate\Contracts\Config\Repository;
use Illuminate\Http\JsonResponse;
use Illuminate\Http\Request;
use Illuminate\Http\Response;
use Illuminate\Support\Facades\Artisan;
use Seampact\Codegen\Runtime\RequirementCall;
use Seampact\Hooks\OperationRef;
use Seampact\Hooks\Purpose;
use Seampact\Hooks\RequestView;
use Seampact\Hooks\RequirementKind;
use Seampact\Hooks\RequirementRequest;
use Seampact\Hooks\ResolvedScope;
use Seampact\Hooks\SubjectRef;
use Seampact\LaravelSpatie\SpatieDecider;
use Seampact\LaravelSpatie\SpatieDeciderOptions;
use Spatie\Permission\Models\Permission;
use Spatie\Permission\PermissionRegistrar;

/** The spatie consumer's control routes: a team-aware seed of the sqlite file, and a probe of one user across teams. */
final class SpatieControlController
{
    private const DATABASE_FILE = 'spatie.sqlite';
    private const GUARD = 'web';
    private const RIGHT = 'tasks.update';

    /** Recreates the schema, then gives each `{user, permission, team}` of the body its grant in that team. */
    public function seed(Request $request, PermissionRegistrar $registrar, Repository $config): Response
    {
        if ($config->get('permission.teams') !== true) {
            return new Response('Start the app with SEAMPACT_SPATIE_ADAPTER=on to seed it.', 409, ['Content-Type' => 'text/plain']);
        }

        $path = storage_path(self::DATABASE_FILE);
        if (!is_file($path)) {
            touch($path);
        }
        Artisan::call('migrate:fresh', ['--force' => true]);

        foreach (self::grantsOf($request) as $grant) {
            $user = User::query()->firstOrCreate(['external_id' => $grant['user']], ['name' => $grant['user']]);
            $registrar->setPermissionsTeamId($grant['team']);
            Permission::findOrCreate($grant['permission'], self::GUARD);
            $user->givePermissionTo($grant['permission']);
        }
        $registrar->setPermissionsTeamId(null);
        $registrar->forgetCachedPermissions();

        return new Response('', 204);
    }

    /**
     * One user object asked `tasks.update` in each team of `teams` in turn, in this one process, as a worker that serves
     * several requests would: the answer of each team must be that team's, never the previous one's.
     */
    public function staleRelations(Request $request, Gate $gate, PermissionRegistrar $registrar, Repository $config): JsonResponse
    {
        $user = User::query()->where('external_id', (string) $request->query('user'))->firstOrFail();
        $decider = new SpatieDecider($gate, $registrar, $config, new SpatieDeciderOptions([self::RIGHT], static fn (): User => $user, teamScope: 'channel'));
        $answers = [];

        foreach (explode(',', (string) $request->query('teams')) as $team) {
            $answers[] = self::isAllowed($decider, self::updateIn($team, (string) $user->external_id));
        }

        return new JsonResponse(['answers' => $answers]);
    }

    private static function isAllowed(SpatieDecider $decider, RequirementRequest $request): bool
    {
        try {
            $decider->decide($request);

            return true;
        } catch (AuthorizationException) {
            return false;
        }
    }

    private static function updateIn(string $team, string $userId): RequirementRequest
    {
        return new RequirementCall(
            RequirementKind::Right,
            self::RIGHT,
            null,
            new UserPrincipal($userId),
            new SubjectRef('Task', 'probe'),
            [new ResolvedScope('channel', $team)],
            null,
            new Purpose\Route(),
            new OperationRef('tasks', 'updateTask'),
            new RequestView('PATCH', '/', []),
        );
    }

    /** @return list<array{user: string, permission: string, team: string}> */
    private static function grantsOf(Request $request): array
    {
        $grants = [];

        foreach ($request->json('grants', []) as $grant) {
            if (!is_array($grant) || !is_string($grant['user'] ?? null) || !is_string($grant['permission'] ?? null) || !is_string($grant['team'] ?? null)) {
                throw new \InvalidArgumentException('Each grant is {"user": string, "permission": string, "team": string}.');
            }
            $grants[] = ['user' => $grant['user'], 'permission' => $grant['permission'], 'team' => $grant['team']];
        }

        return $grants;
    }
}
