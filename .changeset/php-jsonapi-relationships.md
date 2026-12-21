---
---

The PHP boundary renders JSON:API relationships: it reads the `include` parameter, writes each requested relationship and the `included` records, and answers 500 when the handler leaves a requested relationship out.
