import { request } from './api'

export type Collaborator = { id: number; name: string; role: 'editor' | 'viewer' }

export const serverApi = {
  login: (key: string) =>
    request<void>('/api/session', { method: 'POST', body: JSON.stringify({ key }) }),
  logout: () => request<void>('/api/session', { method: 'DELETE' }),
  members: (id: string) => request<Collaborator[]>('/api/projects/' + id + '/members'),
  setMember: (id: string, name: string, role: Collaborator['role']) =>
    request<void>('/api/projects/' + id + '/members', { method: 'PUT', body: JSON.stringify({ name, role }) }),
  removeMember: (id: string, uid: number) =>
    request<void>('/api/projects/' + id + '/members/' + uid, { method: 'DELETE' }),
}
