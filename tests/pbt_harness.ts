export class Rng {
  private state: bigint;

  constructor(seed: bigint) {
    this.state = seed & 0xffff_ffff_ffff_ffffn;
  }

  nextU64(): bigint {
    this.state = (this.state + 0x9e37_79b9_7f4a_7c15n) & 0xffff_ffff_ffff_ffffn;
    let z = this.state;
    z = ((z ^ (z >> 30n)) * 0xbf58_476d_1ce4_e5b9n) & 0xffff_ffff_ffff_ffffn;
    z = ((z ^ (z >> 27n)) * 0x94d0_49bb_1331_11ebn) & 0xffff_ffff_ffff_ffffn;
    return (z ^ (z >> 31n)) & 0xffff_ffff_ffff_ffffn;
  }

  bool(): boolean {
    return (this.nextU64() & 1n) === 1n;
  }

  int(lo: number, hiInclusive: number): number {
    if (hiInclusive <= lo) return lo;
    const span = BigInt(hiInclusive - lo + 1);
    return lo + Number(this.nextU64() % span);
  }

  float(lo: number, hi: number): number {
    const u = Number(this.nextU64() >> 40n) / (1 << 24);
    return lo + (hi - lo) * u;
  }

  pick<T>(arr: readonly T[]): T {
    return arr[this.int(0, arr.length - 1)];
  }
}

export function checkProp(name: string, cases: number, fn: (rng: Rng, idx: number) => void): void {
  const seed = 0xcafe_babe_2026_1227n ^ BigInt(name.split("").reduce((a, c) => (a * 31 + c.charCodeAt(0)) | 0, 7));
  const rng = new Rng(seed);
  for (let i = 0; i < cases; i++) {
    try {
      fn(rng, i);
    } catch (err) {
      throw new Error(`PBT ${name} failed at case ${i}: ${err instanceof Error ? err.message : String(err)}`);
    }
  }
}
