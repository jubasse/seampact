package io.github.jubasse.seampact.runner

import io.github.jubasse.seampact.ir.bundle.BundleSource
import io.github.jubasse.seampact.ir.config.AppConfig
import io.github.jubasse.seampact.ir.config.AppConfigRead
import io.github.jubasse.seampact.ir.config.AppConfigReader
import io.github.jubasse.seampact.ir.config.ConfigSource
import io.github.jubasse.seampact.ir.config.EntryView
import kotlinx.serialization.json.Json
import kotlinx.serialization.json.JsonObject
import java.io.Serializable
import java.nio.file.Path

/**
 * What the build must know of the app config before a run: the output root of each JVM entry (the generated Java
 * sources), the `path` sources a run or its documents read (its inputs), the `maven` bundle sources it resolves (also those the
 * documents read, which the binary gets as handed-over bundles), and whether it has seampact OpenAPI
 * documents, with the files and directories they are written to. The binary is needed for a `path` source or a
 * document only. An app config that does not read has an empty layout; the run then refuses it with its problems.
 */
public data class ConfigLayout(
    val entryRoots: List<String>,
    val pathSources: List<String>,
    val mavenSources: List<String>,
    val documents: Boolean,
    val documentFiles: List<String>,
    val documentDirectories: List<String>,
) : Serializable {
    val needsBinary: Boolean get() = pathSources.isNotEmpty() || documents

    public companion object {
        private const val serialVersionUID: Long = 2

        public val EMPTY: ConfigLayout = ConfigLayout(emptyList(), emptyList(), emptyList(), documents = false, emptyList(), emptyList())

        public fun of(config: AppConfig): ConfigLayout {
            // The sources a run reads: those of this runner's entries, and those the binary reads for the documents.
            val read = (EntryView.usedSources(config) + documentSources(config)).distinct().mapNotNull { config.sources[it] }
            val documents = documentsAsked(config)
            val outputs = if (documents) DocumentOutputs.of(config) else DocumentOutputs.NONE

            return ConfigLayout(
                entryRoots = config.entries.map { it.root.toString() },
                pathSources = read.filterIsInstance<ConfigSource.Local>().map { it.directory.toString() },
                mavenSources = read.filterIsInstance<ConfigSource.Bundle>()
                    .map { it.source }
                    .filterIsInstance<BundleSource.MavenArtefact>()
                    .map { it.coordinates }
                    .distinct(),
                documents = documents,
                documentFiles = outputs.files.map { it.toString() },
                documentDirectories = outputs.directories.map { it.toString() },
            )
        }

        /** The layout of the app config [appDirectory] holds or [dslTree] writes; [EMPTY] when it does not read. */
        public fun read(appDirectory: Path, dslTree: String?, dslName: String): ConfigLayout = when (val read = readAppConfig(appDirectory, dslTree, dslName)) {
            is AppConfigRead.Read -> of(read.config)
            is AppConfigRead.Refused -> EMPTY
        }
    }
}

/** Reads the app config [appDirectory] holds, or the DSL tree [dslTree] the build file writes as [dslName] (A42). */
public fun readAppConfig(appDirectory: Path, dslTree: String?, dslName: String): AppConfigRead =
    if (dslTree == null) {
        AppConfigReader.readFile(appDirectory.resolve(AppConfigReader.FILE_NAME), AppConfigReader.FILE_NAME)
    } else {
        AppConfigReader.readDsl(Json.decodeFromString(JsonObject.serializer(), dslTree), dslName, appDirectory)
    }
