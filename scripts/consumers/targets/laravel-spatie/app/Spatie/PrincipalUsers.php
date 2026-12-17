<?php

declare(strict_types=1);

namespace App\Spatie;

use App\Generated\Tasks\Laravel\UserPrincipal;
use App\Models\User;
use Illuminate\Auth\Access\AuthorizationException;
use Seampact\Hooks\RequirementRequest;

/** Finds the spatie user of the contract's principal; a caller the app does not know has no permission. */
final class PrincipalUsers
{
    public function userFor(RequirementRequest $request): User
    {
        $principal = $request->principal();
        $user = $principal instanceof UserPrincipal ? User::query()->where('external_id', $principal->userId)->first() : null;

        return $user ?? throw new AuthorizationException('No spatie user stands for this caller.');
    }
}
