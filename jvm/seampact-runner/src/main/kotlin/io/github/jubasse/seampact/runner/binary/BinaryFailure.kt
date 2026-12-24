package io.github.jubasse.seampact.runner.binary

/** Why a build plugin does not run the seampact binary, with the codes of every seampact launcher. */
public enum class BinaryFailureCode(public val code: String) {
    PLATFORM_UNSUPPORTED("binary.platform-unsupported"),

    /** The file is a build for another platform than the host's. */
    PLATFORM_MISMATCH("binary.platform-mismatch"),
    PIN_MISSING("binary.pin-missing"),
    PIN_INVALID("binary.pin-invalid"),
    HASH_MISMATCH("binary.hash-mismatch"),
    CACHE_UNSAFE("binary.cache-unsafe"),

    /** The cache directory is relative, so the working directory would decide where the binary runs from. */
    CACHE_UNAVAILABLE("binary.cache-unavailable"),

    /** The file the pin names cannot be read. */
    FETCH_FAILED("binary.fetch-failed"),

    /** The system could not execute the binary. */
    START_FAILED("binary.start-failed"),

    /** The build plugin could not resolve the pinned release artefact through the build's repositories. */
    ARTEFACT_UNRESOLVED("binary.artefact-unresolved"),

    /** The binary printed a layout this plugin does not read. */
    LAYOUT_UNREADABLE("binary.layout-unreadable"),
}

/** One named reason and its fix. */
public data class BinaryFailure(val code: BinaryFailureCode, val message: String, val fix: String)
