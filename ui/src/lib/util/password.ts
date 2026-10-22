// Password strength estimate (0..4). Pure, unit tested.

const COMMON = ['123456', 'password', 'contraseña', 'qwerty', '111111', 'abc123', 'iloveyou', 'admin', 'letmein', '000000', 'astra'];

export type Strength = 0 | 1 | 2 | 3 | 4;

export function passwordStrength(pw: string): Strength {
  if (!pw) return 0;
  const lower = pw.toLowerCase();
  if (COMMON.some((c) => lower === c || (lower.includes(c) && pw.length < c.length + 4))) return 1;
  let pool = 0;
  if (/[a-z]/.test(pw)) pool += 26;
  if (/[A-Z]/.test(pw)) pool += 26;
  if (/\d/.test(pw)) pool += 10;
  if (/[^a-zA-Z0-9]/.test(pw)) pool += 33;
  const unique = new Set(pw).size;
  // penalise repetition: effective length grows with unique characters
  const effLen = Math.min(pw.length, unique * 2.2);
  const bits = effLen * Math.log2(Math.max(pool, 2));
  if (bits < 30) return 1;
  if (bits < 50) return 2;
  if (bits < 72) return 3;
  return 4;
}

export const STRENGTH_KEYS = ['empty', 'weak', 'fair', 'good', 'strong'] as const;
