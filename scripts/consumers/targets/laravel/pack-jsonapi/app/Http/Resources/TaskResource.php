<?php

declare(strict_types=1);

namespace App\Http\Resources;

use App\Generated\Tasks\TasksJsonApiResource;
use App\Models\TaskModel;

/**
 * A task's JSON:API resource, everything inherited from the generated base class.
 *
 * @extends TasksJsonApiResource<TaskModel>
 */
final class TaskResource extends TasksJsonApiResource
{
}
