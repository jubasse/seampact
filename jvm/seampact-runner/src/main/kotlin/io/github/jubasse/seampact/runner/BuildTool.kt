package io.github.jubasse.seampact.runner

/**
 * The build tool a run serves, as its refusals name it: the fix of a seampact binary the build's repositories do not
 * resolve, and the setting the binary cache directory comes from, which a relative cache refusal names.
 */
public data class BuildTool(
    val unresolvedBinaryFix: String,
    val binaryCacheSetting: String,
)
