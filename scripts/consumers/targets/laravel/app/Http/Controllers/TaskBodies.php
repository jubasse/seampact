<?php

declare(strict_types=1);

namespace App\Http\Controllers;

use App\Generated\Tasks\Schemas\Task;

/** What a task reply carries for one task: the generated record itself; the pack-jsonapi variant replaces this file. */
final class TaskBodies
{
    private function __construct()
    {
    }

    public static function of(Task $task): Task
    {
        return $task;
    }
}
