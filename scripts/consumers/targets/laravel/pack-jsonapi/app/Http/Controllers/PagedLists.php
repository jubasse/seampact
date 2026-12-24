<?php

declare(strict_types=1);

namespace App\Http\Controllers;

use App\Generated\Tasks\ListChannelsPage;
use App\Generated\Tasks\ListChannelsRequest;
use App\Generated\Tasks\ListChannelsResponse200;
use App\Generated\Tasks\ListChannelsResult;
use App\Generated\Tasks\ListTasksPage;
use App\Generated\Tasks\ListTasksRequest;
use App\Generated\Tasks\ListTasksResponse200;
use App\Generated\Tasks\ListTasksResult;
use App\Generated\Tasks\Schemas\Task;
use App\Generated\TasksAbsoluteUrls\ListNotesPage;
use App\Generated\TasksAbsoluteUrls\ListNotesRequest;
use App\Generated\TasksAbsoluteUrls\ListNotesResponse200;
use App\Generated\TasksAbsoluteUrls\ListNotesResult;
use Seampact\ConsumerSuite\SampleData;
use Seampact\ConsumerSuite\ScriptedAnswers;

/**
 * The paged lists of the pack-jsonapi contract, paged by number: each page gives the total its links and `meta` read,
 * and the tasks are JSON:API resources. It replaces the reference variant's file.
 */
final class PagedLists
{
    private const SAMPLE_TOTAL = 3;

    private function __construct()
    {
    }

    public static function listChannels(ListChannelsRequest $request): ListChannelsResult
    {
        $channels = [SampleData::channel(SampleData::GENERAL_CHANNEL_ID)];

        return new ListChannelsResponse200(new ListChannelsPage($channels, count($channels)));
    }

    public static function listTasks(ListTasksRequest $request): ListTasksResult
    {
        return ScriptedAnswers::answer(
            'listTasks',
            200,
            static function (array $body): ListTasksResult {
                $tasks = array_map(SampleData::taskOf(...), is_array($body['items'] ?? null) ? array_values(array_filter($body['items'], is_array(...))) : []);

                return self::tasksPage($tasks, is_int($body['total'] ?? null) ? $body['total'] : count($tasks));
            },
        ) ?? self::sampleTasksPage(SampleData::listedTasks($request->contractInput()->query->state));
    }

    /**
     * The sample page: the one new task out of the sample total, or the tasks in the states the client filters on.
     *
     * @param list<Task> $tasks
     */
    private static function sampleTasksPage(array $tasks): ListTasksResult
    {
        return self::tasksPage($tasks, max(count($tasks), self::SAMPLE_TOTAL));
    }

    /** @param list<Task> $tasks */
    private static function tasksPage(array $tasks, int $total): ListTasksResult
    {
        return new ListTasksResponse200(new ListTasksPage(array_map(TaskBodies::of(...), $tasks), $total));
    }

    public static function listNotes(ListNotesRequest $request): ListNotesResult
    {
        $notes = [SampleData::note(SampleData::FIRST_NOTE_ID)];

        return new ListNotesResponse200(new ListNotesPage($notes, count($notes)));
    }
}
