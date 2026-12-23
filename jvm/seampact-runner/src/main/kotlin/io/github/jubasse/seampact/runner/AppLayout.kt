package io.github.jubasse.seampact.runner

import io.github.jubasse.seampact.runner.binary.BinaryFailure
import io.github.jubasse.seampact.runner.binary.BinaryFailureCode
import io.github.jubasse.seampact.runner.binary.BinaryOutput
import kotlinx.serialization.json.Json
import kotlinx.serialization.json.JsonElement
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.boolean
import kotlinx.serialization.json.contentOrNull
import kotlinx.serialization.json.jsonArray
import kotlinx.serialization.json.jsonObject
import kotlinx.serialization.json.jsonPrimitive
import java.io.Serializable

/**
 * What the build must know of the app before a run, as `seampact layout` prints it: the output root of each entry, the
 * `path` sources the run reads (its inputs), the coordinates of the `maven` bundles the build resolves, by source, and
 * the files and directories of the OpenAPI documents. Every path is absolute.
 */
public data class AppLayout(
    val allowLocal: Boolean,
    val entries: List<EntryLayout>,
    val pathSources: List<String>,
    val mavenSources: Map<String, String>,
    val documentFiles: List<String>,
    val documentDirectories: List<String>,
) : Serializable {
    /** The entries whose files are Java sources of the build. */
    val springEntries: List<EntryLayout> get() = entries.filter { it.use == SPRING_BOOT_USE }

    public companion object {
        private const val serialVersionUID: Long = 3
        private const val SPRING_BOOT_USE = "spring-boot"

        public val EMPTY: AppLayout = AppLayout(allowLocal = true, emptyList(), emptyList(), emptyMap(), emptyList(), emptyList())
    }
}

/** A target entry: its id, its target's short name, and the directory its files are written to. */
public data class EntryLayout(val id: String, val use: String, val root: String) : Serializable {
    private companion object {
        private const val serialVersionUID: Long = 1
    }
}

/**
 * The layout, or the [problem] that left it empty. A build reads the layout while it is configured, where a refusal
 * would stop every other task, so it keeps the problem and the seampact task fails with it.
 */
public data class AppLayoutRead(val layout: AppLayout, val problem: String?) : Serializable {
    private companion object {
        private const val serialVersionUID: Long = 1
    }
}

/** Asks the pinned binary for the layout of the app. */
public fun readAppLayout(settings: LaunchSettings): AppLayoutRead {
    val printed = CapturedOutput()

    return when (val outcome = launch(settings, LaunchCommand.LAYOUT, printed)) {
        is LaunchOutcome.Refused -> unread(outcome.text)
        is LaunchOutcome.Exited -> if (outcome.status == 0) {
            parsedLayout(printed.standardOutput.joinToString("\n"))
        } else {
            unread((printed.standardError + exitText(LaunchCommand.LAYOUT, outcome.status)).joinToString("\n"))
        }
    }
}

/** The line a build fails with when the binary exits with [status]; the binary printed the reason itself. */
public fun exitText(command: LaunchCommand, status: Int): String = "seampact ${command.command} exited with status $status."

private const val LAYOUT_FORMAT = "seampact-layout/1"

private class CapturedOutput : BinaryOutput {
    val standardOutput = mutableListOf<String>()
    val standardError = mutableListOf<String>()

    override fun standardOutput(line: String) {
        standardOutput += line
    }

    override fun standardError(line: String) {
        standardError += line
    }
}

private fun unread(problem: String) = AppLayoutRead(AppLayout.EMPTY, problem)

internal fun parsedLayout(text: String): AppLayoutRead {
    val printed = try {
        Json.parseToJsonElement(text).jsonObject
    } catch (failure: IllegalArgumentException) {
        return unreadable("it is not a JSON object (${failure.message?.lineSequence()?.first()})")
    }

    val format = (printed["format"] as? JsonPrimitive)?.contentOrNull
    if (format != LAYOUT_FORMAT) return unreadable("its format is '$format', and this plugin reads '$LAYOUT_FORMAT'")

    return try {
        AppLayoutRead(layoutOf(printed), null)
    } catch (failure: NoSuchElementException) {
        unreadable("${failure.message}")
    } catch (failure: IllegalArgumentException) {
        unreadable("${failure.message}")
    }
}

private fun unreadable(reason: String): AppLayoutRead {
    val failure = BinaryFailure(
        BinaryFailureCode.LAYOUT_UNREADABLE,
        "The layout the seampact binary printed is not read: $reason.",
        "Use the plugin and the binary of one seampact release: remove the binary override, or move it to the plugin's release.",
    )

    return unread(refusedBy(failure).text)
}

private fun layoutOf(printed: JsonObject): AppLayout {
    val sources = printed.member("sources").jsonArray.map { it.jsonObject }
    val documents = printed.member("documents").jsonObject

    return AppLayout(
        allowLocal = printed.member("allowLocal").jsonPrimitive.boolean,
        entries = printed.member("entries").jsonArray.map { entry ->
            EntryLayout(entry.jsonObject.text("id"), entry.jsonObject.text("use"), entry.jsonObject.text("root"))
        },
        pathSources = sources.filter { "path" in it }.map { it.text("path") },
        mavenSources = sources.filter { "maven" in it }.associate { it.text("name") to it.text("maven") },
        documentFiles = documents.texts("files"),
        documentDirectories = documents.texts("directories"),
    )
}

private fun JsonObject.member(name: String): JsonElement = this[name] ?: throw NoSuchElementException("it has no '$name'")

private fun JsonObject.text(name: String): String = member(name).jsonPrimitive.content

private fun JsonObject.texts(name: String): List<String> = member(name).jsonArray.map { it.jsonPrimitive.content }
