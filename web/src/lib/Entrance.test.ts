import { cleanup, fireEvent, render, screen } from '@testing-library/svelte';
import { tick } from 'svelte';
import { afterEach, beforeEach, expect, test, vi } from 'vitest';
import Entrance from './Entrance.svelte';
import { FakeSocket, fetchMock, installFakes, removeFakes } from './testing';

beforeEach(installFakes);
afterEach(() => {
	cleanup();
	removeFakes();
});

const access = (password: boolean, loggedIn: boolean) => new Response(JSON.stringify({ password, loggedIn }));
const entered = () => new Response(null, { status: 204 });
const refused = (status: number, message: string) => new Response(JSON.stringify({ message }), { status });

const field = (name: string) => screen.getByLabelText<HTMLInputElement>(name);
const button = (name: string) => screen.getByRole<HTMLButtonElement>('button', { name });
const alert = () => vi.waitFor(() => screen.getByRole('alert'));
const dashboardShown = () => vi.waitFor(() => screen.getByRole('heading', { name: 'Home' }));

async function opened(...replies: Response[]) {
	for (const reply of replies) fetchMock.mockResolvedValueOnce(reply);
	render(Entrance);
	await vi.waitFor(() => expect(screen.queryByText('Opening…')).toBeNull());
}

function lastSent() {
	const [path, init] = fetchMock.mock.lastCall!;
	return { path, method: init?.method, body: init?.body ? JSON.parse(String(init.body)) : undefined };
}

test('it says it is opening while it asks the server whether to log in', async () => {
	fetchMock.mockReturnValue(new Promise(() => {}));
	render(Entrance);
	await tick();

	expect(screen.getByText('Opening…')).toBeTruthy();
	expect(fetchMock.mock.lastCall![0]).toBe('/api/access');
	expect(FakeSocket.all).toEqual([]);
});

test('a device already logged in sees the home at once', async () => {
	await opened(access(true, true));

	await dashboardShown();
	expect(FakeSocket.all).toHaveLength(1);
	expect(screen.queryByLabelText('Password')).toBeNull();
});

test('the password is chosen, twice the same, the first time', async () => {
	await opened(access(false, false));
	expect(screen.getByRole('heading', { name: 'Choose the password of the home' })).toBeTruthy();
	expect(screen.getByText('Everyone in the household will log in with it, once per device.')).toBeTruthy();
	expect(field('Password').type).toBe('password');
	expect(field('Password').autocomplete).toBe('new-password');
	expect(field('Password again').type).toBe('password');
	expect(field('Password').value).toBe('');
	expect(field('Password again').value).toBe('');

	await fireEvent.input(field('Password'), { target: { value: 'correct horse battery' } });
	await fireEvent.input(field('Password again'), { target: { value: 'correct horse batery' } });
	await fireEvent.click(button('Choose this password'));
	expect((await alert()).textContent).toBe('The two passwords differ');
	expect(fetchMock).toHaveBeenCalledTimes(1);

	fetchMock.mockResolvedValueOnce(entered());
	await fireEvent.input(field('Password again'), { target: { value: 'correct horse battery' } });
	const pageWouldReload = await fireEvent.submit(button('Choose this password').form!);

	expect(pageWouldReload).toBe(false);
	expect(lastSent()).toEqual({ path: '/api/access/setup', method: 'POST', body: { password: 'correct horse battery' } });
	await dashboardShown();
});

test('a password the server refuses is explained and can be chosen again', async () => {
	await opened(access(false, false), refused(422, 'A password has between 8 and 128 characters'));

	await fireEvent.input(field('Password'), { target: { value: 'short' } });
	await fireEvent.input(field('Password again'), { target: { value: 'short' } });
	await fireEvent.click(button('Choose this password'));

	expect((await alert()).textContent).toBe('A password has between 8 and 128 characters');
	expect(screen.queryByRole('heading', { name: 'Home' })).toBeNull();
	expect(field('Password').value).toBe('');
	expect(field('Password again').value).toBe('');
	fetchMock.mockResolvedValueOnce(entered());
	await fireEvent.input(field('Password'), { target: { value: 'correct horse battery' } });
	await fireEvent.input(field('Password again'), { target: { value: 'correct horse battery' } });
	await fireEvent.click(button('Choose this password'));
	await dashboardShown();
});

test('logging in sends the password and shows the home', async () => {
	await opened(access(true, false), entered());
	expect(screen.getByRole('heading', { name: 'Log in' })).toBeTruthy();
	expect(screen.getByText('Enter the password of the home.')).toBeTruthy();
	expect(field('Password').autocomplete).toBe('current-password');
	expect(field('Password').value).toBe('');
	expect(screen.queryByLabelText('Password again')).toBeNull();

	await fireEvent.input(field('Password'), { target: { value: 'correct horse battery' } });
	await fireEvent.click(button('Log in'));

	expect(lastSent()).toEqual({ path: '/api/access/login', method: 'POST', body: { password: 'correct horse battery' } });
	await dashboardShown();
});

test('a wrong password is told and the field emptied', async () => {
	await opened(access(true, false), refused(401, 'This is not the password of the home'));

	await fireEvent.input(field('Password'), { target: { value: 'wrong horse battery' } });
	await fireEvent.click(button('Log in'));

	expect((await alert()).textContent).toBe('This is not the password of the home');
	expect(field('Password').value).toBe('');
	expect(FakeSocket.all).toEqual([]);
});

test('the button waits for the answer, so a password is not sent twice', async () => {
	await opened(access(true, false));
	fetchMock.mockReturnValueOnce(new Promise(() => {}));

	await fireEvent.input(field('Password'), { target: { value: 'correct horse battery' } });
	await fireEvent.click(button('Log in'));

	expect(button('Log in').disabled).toBe(true);
});

test('a home that cannot be reached is told, without any device, and opens once it answers', async () => {
	fetchMock.mockRejectedValueOnce(new TypeError('offline'));
	render(Entrance);
	await vi.advanceTimersByTimeAsync(0);

	expect(screen.getByRole('alert').textContent).toBe('The home cannot be reached');
	expect(screen.getByText('Trying again…')).toBeTruthy();
	expect(FakeSocket.all).toEqual([]);
	fetchMock.mockResolvedValueOnce(new Response('bad gateway', { status: 502 }));
	await vi.advanceTimersByTimeAsync(2000);
	expect(screen.getByRole('alert').textContent).toBe('The home cannot be reached');
	expect(fetchMock).toHaveBeenCalledTimes(2);

	fetchMock.mockResolvedValueOnce(access(true, false));
	await vi.advanceTimersByTimeAsync(1999);
	expect(fetchMock).toHaveBeenCalledTimes(2);
	await vi.advanceTimersByTimeAsync(1);
	expect(screen.getByRole('heading', { name: 'Log in' })).toBeTruthy();
	expect(screen.queryByRole('alert')).toBeNull();
	await vi.advanceTimersByTimeAsync(60_000);
	expect(fetchMock).toHaveBeenCalledTimes(3);
});

test('a closed page stops asking for the home', async () => {
	fetchMock.mockRejectedValueOnce(new TypeError('offline'));
	const waiting = render(Entrance);
	await vi.advanceTimersByTimeAsync(0);
	waiting.unmount();
	await vi.advanceTimersByTimeAsync(60_000);
	expect(fetchMock).toHaveBeenCalledTimes(1);

	fetchMock.mockRejectedValueOnce(new TypeError('offline'));
	render(Entrance).unmount();
	await vi.advanceTimersByTimeAsync(60_000);
	expect(fetchMock).toHaveBeenCalledTimes(2);
});

test('logging out goes back to an empty login, without what went wrong before', async () => {
	await opened(access(true, false), refused(401, 'This is not the password of the home'), entered());
	await fireEvent.input(field('Password'), { target: { value: 'wrong horse battery' } });
	await fireEvent.click(button('Log in'));
	await alert();
	await fireEvent.input(field('Password'), { target: { value: 'correct horse battery' } });
	await fireEvent.click(button('Log in'));
	await dashboardShown();
	fetchMock.mockResolvedValueOnce(entered());

	await fireEvent.click(button('Log out'));

	expect(lastSent()).toEqual({ path: '/api/access/logout', method: 'POST', body: {} });
	await vi.waitFor(() => screen.getByRole('heading', { name: 'Log in' }));
	expect(screen.queryByRole('heading', { name: 'Home' })).toBeNull();
	expect(screen.queryByRole('alert')).toBeNull();
	expect(field('Password').value).toBe('');
});

test('logging out everywhere ends every session and goes back to the login', async () => {
	await opened(access(true, true), entered());
	await dashboardShown();

	await fireEvent.click(button('Log out everywhere'));

	expect(lastSent()).toEqual({ path: '/api/access/logout-everywhere', method: 'POST', body: {} });
	await vi.waitFor(() => screen.getByRole('heading', { name: 'Log in' }));
});

test('a log out that fails is told and keeps the home shown', async () => {
	await opened(access(true, true), refused(500, 'Storage failed: disk is full'));
	await dashboardShown();

	await fireEvent.click(button('Log out everywhere'));

	expect((await alert()).textContent).toBe('Storage failed: disk is full');
	expect(screen.getByRole('heading', { name: 'Home' })).toBeTruthy();
});
