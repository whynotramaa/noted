// FNV-1a, 32-bit: turns any seed into a stable number.
// The same name always gives the same number, so the same face.
export function hashSeed(input) {
    let hash = 2166136261;
    for (let i = 0; i < input.length; i++) {
        hash ^= input.charCodeAt(i);
        hash = Math.imul(hash, 16777619);
    }
    return hash >>> 0;
}
