<?php

declare(strict_types=1);

namespace App\Http\Controllers;

use App\Generated\Tasks\Schemas\Task;
use App\Http\Resources\TaskResource;
use App\Models\TaskModel;

/** What a task reply carries for one task: a JSON:API resource over its Eloquent model. It replaces the reference variant's file. */
final class TaskBodies
{
    private function __construct()
    {
    }

    public static function of(Task $task): TaskResource
    {
        return new TaskResource(TaskModel::ofRecord($task));
    }
}
