package io.github.jubasse.seampact.runner

import io.github.jubasse.seampact.runner.binary.BinaryInstaller
import io.github.jubasse.seampact.runner.binary.BinaryOutput
import io.github.jubasse.seampact.runner.binary.BinaryPin
import io.github.jubasse.seampact.runner.fixtures.writeReleaseArtefact
import org.junit.jupiter.api.condition.DisabledOnOs
import org.junit.jupiter.api.condition.OS
import org.junit.jupiter.api.io.TempDir
import java.nio.file.Files
import java.nio.file.Path
import kotlin.io.path.exists
import kotlin.io.path.listDirectoryEntries
import kotlin.io.path.writeText
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertIs
import kotlin.test.assertTrue

// The binary is a shell stub: what reaches it, and what comes back, is what the launcher answers for.
@DisabledOnOs(OS.WINDOWS)
class LaunchTest {
    @TempDir
    lateinit var directory: Path

    private val standardOutput = mutableListOf<String>()
    private val standardError = mutableListOf<String>()
    private val recorded = object : BinaryOutput {
        override fun standardOutput(line: String) {
            standardOutput += line
        }

        override fun standardError(line: String) {
            standardError += line
        }
    }

    private val app: Path get() = Files.createDirectories(directory.resolve("app"))
    private val temporary: Path get() = directory.resolve("tmp")

    @Test
    fun passesTheConfigFileTheRunArgumentsAndTheEnvironmentAndGivesTheStatusBack() {
        app.resolve("seampact.config.yaml").writeText("targets: []\n")
        val stub = stub("echo \"\$PWD\"\necho \"\$@\"\necho \"\$MARK\"\necho refused >&2\nexit 7")

        val outcome = launch(
            settings(stub),
            LaunchCommand.CHECK,
            recorded,
            RunArguments(mapOf("b:b" to "2", "a:a" to "1"), mapOf("contract" to directory.resolve("bundle")), directory.resolve("build")),
        )

        val config = app.resolve("seampact.config.yaml")
        assertEquals(LaunchOutcome.Exited(7), outcome)
        assertEquals(listOf("$app", "check --config $config --installed a:a=1 --installed b:b=2" +
            " --bundle-directory contract=${directory.resolve("bundle")} --build-directory ${directory.resolve("build")}", "kept"), standardOutput)
        assertEquals(listOf("refused"), standardError)
    }

    @Test
    fun handsTheDslTreeOverAndRemovesItsFile() {
        val outcome = launch(settings(stub("cat \"\$3\"\nshift 3\necho \"\$@\""), dslTree = "{\"targets\":[]}\n"), LaunchCommand.GENERATE, recorded)

        assertEquals(LaunchOutcome.Exited(0), outcome)
        assertEquals(listOf("{\"targets\":[]}", "--app-directory $app --config-name the test DSL"), standardOutput)
        assertEquals(emptyList(), temporary.listDirectoryEntries(), "the DSL's file is removed after the run")
    }

    @Test
    fun refusesADslBesideAConfigFileAndRunsNothing() {
        app.resolve("seampact.config.yaml").writeText("targets: []\n")

        val outcome = launch(settings(stub("echo ran"), dslTree = "{}"), LaunchCommand.GENERATE, recorded)

        assertEquals("config.file.beside-dsl", assertIs<LaunchOutcome.Refused>(outcome).code)
        assertEquals(emptyList(), standardOutput)
    }

    @Test
    fun aSignalGivesTheShellsStatus() {
        assertEquals(LaunchOutcome.Exited(137), launch(settings(stub("kill -9 $$")), LaunchCommand.GENERATE, recorded))
    }

    @Test
    fun refusesAnotherHashAMissingFileAndAnotherPlatformEachByItsCode() {
        val stub = stub("echo ran")
        val portableExecutable = directory.resolve("other-platform")
        Files.write(portableExecutable, windowsHeader())

        assertRefused("binary.hash-mismatch", BinarySettings(null, emptyMap(), "$stub", "0".repeat(64)))
        assertRefused("binary.fetch-failed", BinarySettings(null, emptyMap(), "${directory.resolve("missing")}", "0".repeat(64)))
        assertRefused("binary.platform-mismatch", pinned(portableExecutable))
        assertRefused("binary.pin-missing", BinarySettings(null, emptyMap(), "$stub", null))
        assertRefused("binary.pin-invalid", BinarySettings("2.0.0", emptyMap(), "$stub", null))
        assertFalse(directory.resolve("cache").exists(), "nothing refused reaches the cache")
    }

    @Test
    fun aFileTheSystemCannotExecuteIsNamed() {
        val broken = directory.resolve("broken").also { it.writeText("#!/no/such/interpreter\n") }

        val outcome = launch(settings(broken), LaunchCommand.GENERATE, recorded)

        assertEquals("binary.start-failed", assertIs<LaunchOutcome.Refused>(outcome).code)
    }

    @Test
    fun aReleaseIsResolvedByTheBuildAndAnUnresolvedOneIsNamed() {
        val stub = stub("echo ran")
        val sha256 = BinaryInstaller.sha256Of(stub)
        val everyPlatform = listOf("linux-x86_64", "linux-aarch_64", "osx-x86_64", "osx-aarch_64", "windows-x86_64").associateWith { sha256 }
        val release = BinarySettings("2.0.0", everyPlatform, null, null)
        val artefact = writeReleaseArtefact(stub, directory.resolve("stub.exe.gz"))
        val asked = mutableListOf<String>()

        val resolved = launch(settings(release, resolve = { asked += it.coordinates; artefact }), LaunchCommand.GENERATE, recorded)
        val unresolved = launch(settings(release, resolve = { throw ArtefactUnresolvedException("offline") }), LaunchCommand.GENERATE, recorded)

        assertEquals(LaunchOutcome.Exited(0), resolved)
        assertTrue(asked.single().startsWith("io.github.jubasse.seampact:seampact-compiler:2.0.0:"), "$asked")
        val refused = assertIs<LaunchOutcome.Refused>(unresolved)
        assertTrue(refused.text.startsWith("binary.artefact-unresolved: ") && refused.text.endsWith("offline Fix: add the repository"), refused.text)
    }

    private fun assertRefused(code: String, binary: BinarySettings) {
        val outcome = launch(settings(binary), LaunchCommand.GENERATE, recorded)

        assertEquals(code, assertIs<LaunchOutcome.Refused>(outcome).code)
        assertEquals(emptyList(), standardOutput)
    }

    private fun stub(script: String): Path = directory.resolve("stub").also { it.writeText("#!/bin/sh\n$script\n") }

    private fun pinned(binary: Path) = BinarySettings(null, emptyMap(), "$binary", BinaryInstaller.sha256Of(binary))

    private fun settings(binary: Path, dslTree: String? = null) = settings(pinned(binary), dslTree)

    private fun settings(
        binary: BinarySettings,
        dslTree: String? = null,
        resolve: (BinaryPin.Artifact) -> Path = { error("no artefact to resolve") },
    ) = LaunchSettings(
        buildTool = BuildTool("add the repository", "the test cache"),
        appDirectory = app,
        dslTree = dslTree,
        dslName = "the test DSL",
        binary = binary,
        binaryCacheDirectory = directory.resolve("cache"),
        temporaryDirectory = temporary,
        environment = System.getenv() + ("MARK" to "kept"),
        resolveBinaryArtefact = resolve,
    )

    // `MZ`, the PE header's offset at 0x3c, then `PE\0\0` and the ARM64 machine, which no CI host is on Linux or macOS.
    private fun windowsHeader(): ByteArray = ByteArray(0x50).also {
        "MZ".toByteArray().copyInto(it)
        it[0x3c] = 0x40
        "PE\u0000\u0000".toByteArray().copyInto(it, 0x40)
        it[0x44] = 0x64
        it[0x45] = 0xaa.toByte()
    }
}
