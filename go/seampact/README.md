The framework-free runtime of seampact's Go server targets: request decoding, the check order, replies, errors and idempotency.

Apps get it through the adapter module of their framework. It imports the standard library only and needs Go 1.27; build with 1.27.5 or later, since earlier patches have advisories in `net/http` and `encoding/json/v2`.
