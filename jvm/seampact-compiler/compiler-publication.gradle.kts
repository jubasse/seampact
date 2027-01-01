// The standalone compiler binaries as Maven artefacts (ADR 0010 section 5, The standalone compiler binary): one publication,
// `io.github.jubasse.seampact:seampact-compiler:<version>`, with one artefact of type `exe.gz` per platform classifier, the
// gzipped binary. The binaries come from `-PseampactBinariesDir=<dir>`, the release assets beside their `SHA256SUMS`;
// each is checked against the manifest before it is compressed, so a published file always unpacks to the hash the
// release lists.
// The version is the project's, `version` of `jvm/gradle.properties`, which the release stamp writes. Applied by
// `build.gradle.kts`, and alone by the publication test, which passes `-Pversion`.

import java.security.MessageDigest
import java.util.HexFormat
import java.util.zip.GZIPOutputStream

apply(plugin = "maven-publish")

// Release asset to Maven classifier (ADR 0010): seampact-runner's `BinaryPlatform` holds the same table, and the
// publication test checks that both agree.
val classifierByAssetName = linkedMapOf(
    "seampact-linux-x64" to "linux-x86_64",
    "seampact-linux-arm64" to "linux-aarch_64",
    "seampact-darwin-x64" to "osx-x86_64",
    "seampact-darwin-arm64" to "osx-aarch_64",
    "seampact-win32-x64.exe" to "windows-x86_64",
)
val manifestFileName = "SHA256SUMS"
val binariesDirectoryProperty = "seampactBinariesDir"
val unsetVersion = Project.DEFAULT_VERSION
val stagedSuffix = ".gz"

val binariesDirectory: String? = providers.gradleProperty(binariesDirectoryProperty).orNull
val compilerVersion: String = version.toString()
val stagedDirectory = layout.buildDirectory.dir("compiler-binaries")

val stageCompilerBinaries = tasks.register("stageCompilerBinaries") {
    description = "Checks the release binaries against their SHA256SUMS and stages them for the compiler publication."
    group = PublishingPlugin.PUBLISH_TASK_GROUP
    if (binariesDirectory != null) inputs.dir(binariesDirectory)
    inputs.property("compilerVersion", compilerVersion)
    outputs.dir(stagedDirectory)

    // Local copies: the action must not capture the script, which the configuration cache cannot store.
    val sourceDirectory = binariesDirectory?.let(::file)
    val releaseVersion = compilerVersion
    val assetNames = classifierByAssetName.keys.toList()
    val manifestName = manifestFileName
    val stagingDirectory = stagedDirectory
    val binariesDirectoryFlag = "-P$binariesDirectoryProperty"
    val unsetReleaseVersion = unsetVersion
    val compressedSuffix = stagedSuffix

    fun sha256Of(bytes: ByteArray): String = HexFormat.of().formatHex(MessageDigest.getInstance("SHA-256").digest(bytes))

    // The manifest's hash of each asset; exactly the five assets, each once.
    fun manifestHashes(manifest: File): Map<String, String> {
        val hashes = linkedMapOf<String, String>()
        for (line in manifest.readLines().filter { it.isNotEmpty() }) {
            val asset = line.substringAfter("  ", missingDelimiterValue = "")
            if (asset !in assetNames) throw GradleException("$manifest lists '$asset', which is not a release binary.")
            if (asset in hashes) throw GradleException("$manifest lists '$asset' twice.")
            hashes[asset] = line.substringBefore("  ")
        }
        val missing = assetNames - hashes.keys
        if (missing.isNotEmpty()) throw GradleException("$manifest lists no hash for ${missing.joinToString(", ")}.")

        return hashes
    }

    doLast {
        val source = sourceDirectory ?: throw GradleException(
            "The compiler publication needs $binariesDirectoryFlag=<dir>, the five release binaries beside their $manifestName.",
        )
        if (releaseVersion == unsetReleaseVersion) {
            throw GradleException("The compiler publication needs the release version: `version` in gradle.properties or -Pversion=<version>.")
        }

        val present = source.list()?.toSet() ?: throw GradleException("'$source' is not a directory.")
        val unexpected = present - assetNames - manifestName
        if (unexpected.isNotEmpty()) throw GradleException("'$source' holds files that are no release binary: ${unexpected.sorted().joinToString(", ")}.")

        val hashes = manifestHashes(source.resolve(manifestName))
        val target = stagingDirectory.get().asFile
        target.deleteRecursively()
        target.mkdirs()

        for (asset in assetNames) {
            val binary = source.resolve(asset)
            if (!binary.isFile) throw GradleException("'$binary' is missing; $manifestName lists it.")

            // Read once: the bytes compressed are the bytes hashed.
            val bytes = binary.readBytes()
            val actual = sha256Of(bytes)
            val expected = hashes.getValue(asset)
            if (actual != expected) {
                throw GradleException("'$binary' has the SHA-256 $actual; $manifestName lists $expected. It is not published.")
            }

            GZIPOutputStream(target.resolve(asset + compressedSuffix).outputStream()).use { it.write(bytes) }
        }
    }
}

configure<PublishingExtension> {
    publications {
        create<MavenPublication>("compiler") {
            artifactId = "seampact-compiler"
            for ((asset, assetClassifier) in classifierByAssetName) {
                artifact(stagedDirectory.get().file(asset + stagedSuffix).asFile) {
                    classifier = assetClassifier
                    extension = "exe.gz"
                    builtBy(stageCompilerBinaries)
                }
            }
            pom {
                name = "seampact-compiler"
                description = "The seampact standalone compiler binary, one artefact per platform classifier."
            }
        }
    }
}
