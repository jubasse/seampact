---
---

The Node, PHP, Python and Spring servers no longer answer 304 from a version ETag on an operation whose reply can leave a member out by right, so a caller is never told that a body read with other rights is still current.
