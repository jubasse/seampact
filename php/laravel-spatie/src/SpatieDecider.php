<?php

declare(strict_types=1);

namespace Seampact\LaravelSpatie;

use Illuminate\Contracts\Auth\Access\Gate;
use Illuminate\Contracts\Config\Repository as Config;
use Illuminate\Database\Eloquent\Model;
use Seampact\Codegen\Runtime\Decider;
use Seampact\Hooks\Decision;
use Seampact\Hooks\RequirementKind;
use Seampact\Hooks\RequirementRequest;
use Spatie\Permission\PermissionRegistrar;

/**
 * An opt-in decider that answers rights with spatie/laravel-permission through Laravel's Gate: the ability is the
 * right's permission name, the user is the one `userFor` returns for the principal. With `teamScope`, the scope of
 * that name sets spatie's permission team before each decision and the user's cached `roles` and `permissions` are
 * dropped, or the previous team would still answer; a right without that scope asks the global permissions. A
 * field or sort-key purpose asks the route right's permission unless the mapping names another. A denial throws
 * `AuthorizationException`, which answers the first declared denial code. The app enables it by tagging it with the
 * api's deciders tag; a right it lists wins over a catch-all decider.
 */
final class SpatieDecider implements Decider
{
    public function __construct(
        private readonly Gate $gate,
        private readonly PermissionRegistrar $registrar,
        Config $config,
        private readonly SpatieDeciderOptions $options,
    ) {
        if ($options->teamScope !== null && $config->get('permission.teams') !== true) {
            throw SpatieDeciderException::teamsDisabled($options->teamScope);
        }
    }

    public function names(): array
    {
        return $this->options->rights;
    }

    public function decide(RequirementRequest $request): Decision
    {
        if ($request->kind() === RequirementKind::Rule) {
            throw SpatieDeciderException::ruleRefused($request->name());
        }

        $user = ($this->options->userFor)($request);
        if (!$user instanceof Model) {
            throw SpatieDeciderException::userNotAModel($request->name(), get_debug_type($user));
        }

        $this->selectTeam($request, $user);

        // No argument: spatie reads a string first argument as a guard name, and a decision by name needs none.
        $this->gate->forUser($user)->authorize($this->options->permissions->permissionFor($request->name(), $request->purpose()));

        return new Decision\Allowed();
    }

    private function selectTeam(RequirementRequest $request, Model $user): void
    {
        if ($this->options->teamScope === null) {
            return;
        }

        $this->registrar->setPermissionsTeamId($this->teamIdOf($request));
        $user->unsetRelation('roles')->unsetRelation('permissions');
    }

    private function teamIdOf(RequirementRequest $request): int|string|null
    {
        foreach ($request->scopes() as $scope) {
            if ($scope->scope !== $this->options->teamScope) {
                continue;
            }
            if (is_object($scope->id)) {
                throw SpatieDeciderException::teamIdNotScalar($scope->scope, $request->name());
            }

            return $scope->id;
        }

        return null;
    }
}
