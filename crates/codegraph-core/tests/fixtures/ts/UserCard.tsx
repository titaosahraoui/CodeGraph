'use client';

import React, { forwardRef, lazy, memo, useCallback, useContext, useEffect, useMemo, useState } from 'react';
import { ThemeContext } from './contracts';
import { useAuth } from './useAuth';

export interface UserCardProps {
  userId: string;
  title: string;
}

export const UserModal = lazy(() => import('./UserModal'));

/**
 * Displays a summary card for the {@link UserCardProps user}.
 */
export const UserCard = memo(function UserCard({ userId, title }: UserCardProps) {
  const theme = useContext(ThemeContext);
  const { user } = useAuth();
  const [expanded, setExpanded] = useState(false);
  const heading = useMemo(() => formatHeading(title, theme), [title, theme]);
  const handleToggle = useCallback(() => setExpanded((v) => !v), []);
  const submit = useCallback(() => saveUser(userId), [userId]);

  useEffect(() => {
    trackView(userId);
  }, [userId]);

  async function saveAction() {
    'use server';
    return persist(userId);
  }

  return (
    <>
      <button onClick={handleToggle}>{heading}</button>
      <button onClick={submit} onKeyDown={() => closeModal()}>
        {expanded ? user : saveAction()}
      </button>
      <UserModal />
    </>
  );
});

export const TextInput = forwardRef<HTMLInputElement, { label: string }>((props, ref) => (
  <input ref={ref} aria-label={props.label} />
));
