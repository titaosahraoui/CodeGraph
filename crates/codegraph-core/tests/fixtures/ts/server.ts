import express, { Router, type NextFunction, type Request, type Response } from 'express';

const API_PREFIX = '/api/v1';
const ROUTES = { HEALTH: '/health' };

export const app = express();
export const usersRouter = Router();

export const userController = {
  list() {
    return findAllUsers();
  },
  create: async (body: unknown) => insertUser(body),
};

export function authGuard(req: Request, res: Response, next: NextFunction) {
  next();
}

app.use(express.json());
app.use(authGuard);
app.use(API_PREFIX, usersRouter);
app.get(ROUTES.HEALTH, (req, res) => res.send('ok'));
usersRouter.get('/users', userController.list);
usersRouter.post('/users', userController.create);
