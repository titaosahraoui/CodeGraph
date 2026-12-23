export default async function handler(req: any, res: any) {
  res.json(await listItems());
}
