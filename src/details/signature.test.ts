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
});
