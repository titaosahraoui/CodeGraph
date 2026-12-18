import { createContext } from 'react';
import { z } from 'zod';

/** Unique identifier for a user. */
export type UserId = string;

export interface BaseEntity {
  id: UserId;
}

export enum UserRole {
  Admin = 'admin',
  Member = 'member',
}

export const enum Visibility {
  Public,
  Private,
}

export const ThemeContext = createContext('light');

export const UserSchema = z.object({
  id: z.string(),
  email: z.string().email(),
});

export namespace Limits {
  export const MAX_ITEMS = 100;
  export function clamp(n: number) {
    return Math.min(n, MAX_ITEMS);
  }
}

/** @deprecated Use {@link UserSchema} instead. */
declare const LegacyConfig: Record<string, string>;

export function parse(a: string): string;
export function parse(a: number): number;
export function parse(a: any) {
  return a;
}
