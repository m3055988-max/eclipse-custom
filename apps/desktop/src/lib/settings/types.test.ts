import { describe, expect, it } from 'vitest';
import { shouldReduceMotion } from './types';

describe('shouldReduceMotion', () => {
  it('forces the value when set explicitly', () => {
    expect(shouldReduceMotion('on', false)).toBe(true);
    expect(shouldReduceMotion('off', true)).toBe(false);
  });

  it('follows the OS in system mode', () => {
    expect(shouldReduceMotion('system', true)).toBe(true);
    expect(shouldReduceMotion('system', false)).toBe(false);
  });
});
