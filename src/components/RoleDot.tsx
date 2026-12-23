import { roleColorVar, roleName } from "../map/roleColors";
import type { Role } from "../types/structure";

/** A file's role as a coloured dot, named on hover. */
export function RoleDot({ role }: { role: Role }) {
  return (
    <span
      className="role-dot"
      style={{ background: roleColorVar(role) }}
      title={roleName(role)}
      aria-label={roleName(role)}
    />
  );
}
