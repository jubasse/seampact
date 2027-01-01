---
---

The Node, PHP, Python and Spring Boot servers now leave a restricted response field out, without asking its hook, when the caller has no principal and the right is not open to guests, or when the object holds no text or whole-number id for the right's subject.

The PHP and Spring Boot servers now apply an output field right to a member whose name holds `/` or `~`, which was sent to every caller before.

The Laravel server now writes the values of a map in a reply as the contract declares them, and applies output field rights to the objects below a map, whose restricted members were sent to every caller before.
