/** Returns the requested user record. */
export async function GET(req: Request) {
  return fetchUser(req);
}

export async function DELETE(req: Request) {
  return removeUser(req);
}

export default function ignored() {}
