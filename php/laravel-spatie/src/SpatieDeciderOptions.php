<?php

declare(strict_types=1);

namespace Seampact\LaravelSpatie;

use Closure;
use Illuminate\Contracts\Auth\Access\Authorizable;
use Seampact\Hooks\RequirementRequest;

/** What the app tells the spatie decider: the rights it answers, who asks, and how permissions and teams are read. */
final readonly class SpatieDeciderOptions
{
    /**
     * @param list<string> $rights the rights the decider answers; a decider that names a right wins over a catch-all
     * @param Closure(RequirementRequest): Authorizable $userFor the Eloquent user, using HasRoles, that the request's principal stands for; the principal is null for an anonymous caller and is never the model itself, so no guard user is read instead
     * @param ?string $teamScope the scope whose id is the spatie team; null reads global permissions
     */
    public function __construct(
        public array $rights,
        public Closure $userFor,
        public PermissionMapping $permissions = new PermissionMapping(),
        public ?string $teamScope = null,
    ) {
    }
}
