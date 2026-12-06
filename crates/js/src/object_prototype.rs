// The names `Object.prototype` carries, which the `in` operator finds on any plain object.

/// The names `Object.prototype` carries as own properties, which a key lookup on a plain object
/// finds when the object has no member of that name.
pub const OBJECT_PROTOTYPE_NAMES: [&str; 12] = [
    "constructor",
    "__defineGetter__",
    "__defineSetter__",
    "hasOwnProperty",
    "__lookupGetter__",
    "__lookupSetter__",
    "isPrototypeOf",
    "propertyIsEnumerable",
    "toString",
    "valueOf",
    "__proto__",
    "toLocaleString",
];
