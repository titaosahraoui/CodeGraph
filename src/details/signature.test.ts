import { describe, expect, it } from "vitest";
import { signatureOf } from "./signature";

describe("signatureOf", () => {
  it("stops at the body", () => {
    expect(signatureOf("fn greet(who: String) {\n    shout(who);\n}")).toBe("fn greet(who: String)");
  });

  it("joins a signature spread over lines into one", () => {
    const source = "pub async fn connect(\n    host: &str,\n    port: u16,\n) -> Result<Db, Error> {\n    todo!()\n}";
    expect(signatureOf(source)).toBe("pub async fn connect(host: &str, port: u16) -> Result<Db, Error>");
  });

  it("keeps where clauses", () => {
    expect(signatureOf("fn show<T>(t: T)\nwhere\n    T: Debug,\n{\n}")).toBe("fn show<T>(t: T) where T: Debug");
  });

  it("does not stop at a semicolon inside an array type", () => {
    expect(signatureOf("fn bytes() -> [u8; 4] {\n    [0; 4]\n}")).toBe("fn bytes() -> [u8; 4]");
  });

  it("handles bodiless declarations", () => {
    expect(signatureOf("fn area(&self) -> f64;")).toBe("fn area(&self) -> f64");
    expect(signatureOf("pub struct Point(u32, u32);")).toBe("pub struct Point(u32, u32)");
  });

  it("tracks generics, constraints with object literals, and object return types", () => {
    const fn =
      "export async function foo<T extends { id: string }>(x: T): { ok: boolean; data: T } {\n  return { ok: true, data: x };\n}";
    expect(signatureOf(fn)).toBe(
      "export async function foo<T extends { id: string }>(x: T): { ok: boolean; data: T }",
    );
  });

  it("handles nested generics and object union/intersection return types", () => {
    const nested =
      "function map<T extends Record<string, { id: string }>>(items: Array<T>): Promise<{ count: number; items: T[] }> { return []; }";
    expect(signatureOf(nested)).toBe(
      "function map<T extends Record<string, { id: string }>>(items: Array<T>): Promise<{ count: number; items: T[] }>",
    );

    const union =
      "function parse(raw: string): { ok: true; value: string } | { ok: false; err: string } {\n  return { ok: true, value: raw };\n}";
    expect(signatureOf(union)).toBe(
      "function parse(raw: string): { ok: true; value: string } | { ok: false; err: string }",
    );
  });

  it("does not break on arrow functions (=>) with object return types or params", () => {
    const arrow =
      "const foo = <T extends { id: string }>(x: T, cb: (y: number) => { v: number }): { ok: boolean; data: T } => {\n  return { ok: true, data: x };\n};";
    expect(signatureOf(arrow)).toBe(
      "const foo = <T extends { id: string }>(x: T, cb: (y: number) => { v: number }): { ok: boolean; data: T } =>",
    );

    const exprArrow = "const make = (x: number) => ({ x, ok: true });";
    expect(signatureOf(exprArrow)).toBe("const make = (x: number) => ({ x, ok: true })");
  });

  it("handles nested object return types and default string parameters with braces or angles", () => {
    const nestedObj =
      'function format(sep = "{<>}"): { meta: { len: number }; out: string } {\n  return { meta: { len: 0 }, out: sep };\n}';
    expect(signatureOf(nestedObj)).toBe(
      'function format(sep = "{<>}"): { meta: { len: number }; out: string }',
    );
  });

  it("handles interface and type alias declarations cleanly", () => {
    expect(signatureOf("export interface Store<T extends { id: string }> extends Base<T> {\n  items: T[];\n}")).toBe(
      "export interface Store<T extends { id: string }> extends Base<T>",
    );
    expect(signatureOf("export type Result<T> = { ok: true; data: T } | { ok: false; error: string };")).toBe(
      "export type Result<T> = { ok: true; data: T } | { ok: false; error: string }",
    );
    expect(signatureOf("export type Handler = (req: Request) => { status: number };")).toBe(
      "export type Handler = (req: Request) => { status: number }",
    );
  });
});
