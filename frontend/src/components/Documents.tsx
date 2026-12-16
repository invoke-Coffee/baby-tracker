import { linkHost } from '../links'
import { useMutation, useQueryClient } from '@tanstack/react-query'
import { useState } from 'react'
import { describe, send, sendForm } from '../api'
import { documentHref, type Document } from '../records'
import { invalidateRecords } from '../sync'
import { useToast } from '../toast-context'
import { When } from './Fields'

/** What the picker offers; the server decides by content anyway. */
const ACCEPT = 'application/pdf,image/jpeg,image/png,image/heic,image/heif,.heic,.heif'

const kb = (n: number) => (n < 1 << 20 ? `${Math.max(1, Math.round(n / 1024))} KB` : `${(n / (1 << 20)).toFixed(1)} MB`)

/** Upload a file (camera or files) or save a link, for a child, optionally for a visit. */
export function DocumentForm({ childId, appointmentId, onDone }: { childId: string; appointmentId?: string; onDone: () => void }) {
  const qc = useQueryClient()
  const toast = useToast()
  const [mode, setMode] = useState<'file' | 'link'>('file')
  const [file, setFile] = useState<File | null>(null)
  const [title, setTitle] = useState('')
  const [url, setUrl] = useState('')
  const [dated, setDated] = useState(() => new Date().toISOString())
  const save = useMutation({
    mutationFn: () => {
      const id = crypto.randomUUID()
      if (mode === 'link') {
        return send<Document>('POST', `/api/v1/children/${childId}/documents`, { id, title: title.trim(), url: url.trim(), dated_at: dated, appointment_id: appointmentId ?? null })
      }
      const f = new FormData()
      f.set('id', id)
      if (title.trim()) f.set('title', title.trim())
      f.set('dated_at', dated)
      if (appointmentId) f.set('appointment_id', appointmentId)
      f.set('file', file!)
      return sendForm<Document>(`/api/v1/children/${childId}/documents`, f)
    },
    onSuccess: (d) => {
      invalidateRecords(qc)
      toast({ message: `${d.title} saved` })
      onDone()
    },
  })
  const ready = mode === 'file' ? !!file : title.trim() !== '' && /^https?:\/\/\S+$/i.test(url.trim())
  return (
    <form
      className="stack"
      onSubmit={(e) => {
        e.preventDefault()
        if (ready) save.mutate()
      }}
    >
      <fieldset className="chips" aria-label="Add">
        {(['file', 'link'] as const).map((m) => (
          <label key={m} className={mode === m ? 'chip on' : 'chip'}>
            <input type="radio" name="doc-mode" checked={mode === m} onChange={() => setMode(m)} />
            {m === 'file' ? 'File' : 'Link'}
          </label>
        ))}
      </fieldset>
      {mode === 'file' ? (
        <div>
          <label>
            Photo or PDF
            <input type="file" accept={ACCEPT} aria-describedby="doc-file-hint" onChange={(e) => setFile(e.target.files?.[0] ?? null)} />
          </label>
          <p id="doc-file-hint" className="muted small">
            {file ? `${file.name}, ${kb(file.size)}` : 'Take a photo or choose a PDF, JPEG, PNG or HEIC, up to 20 MB. Photos lose their location data.'}
          </p>
        </div>
      ) : (
        <label>
          Web address
          <input type="url" inputMode="url" placeholder="https://" maxLength={2000} value={url} onChange={(e) => setUrl(e.target.value)} />
        </label>
      )}
      <label>
        Title{mode === 'file' ? ' (optional)' : ''}
        <input maxLength={200} value={title} onChange={(e) => setTitle(e.target.value)} />
      </label>
      <When label="Date" value={dated} onChange={setDated} />
      {save.isError && <p className="error">{describe(save.error)}</p>}
      <button type="submit" className="primary" disabled={!ready || save.isPending}>
        {save.isPending ? (mode === 'file' ? 'Uploading…' : 'Saving…') : 'Save'}
      </button>
    </form>
  )
}

/** Documents as a list: photos with a thumbnail, PDFs download, links open in a new tab. */
export function DocumentList({ docs, onEdit }: { docs: Document[]; onEdit: (d: Document) => void }) {
  return (
    <ul className="list docs">
      {docs.map((d) => (
        <li key={d.id}>
          <a
            href={documentHref(d)}
            {...(d.kind === 'link' ? { target: '_blank', rel: 'noopener noreferrer' } : d.kind === 'pdf' ? { download: '' } : { target: '_blank' })}
          >
            {d.kind === 'image' ? <img src={documentHref(d)} alt="" loading="lazy" width={48} height={48} /> : <span className="doc-icon" aria-hidden="true">{d.kind === 'pdf' ? 'PDF' : '↗'}</span>}
            <span>
              <strong>{d.title}</strong>
              <span className="muted small meta">
                {new Date(d.dated_at).toLocaleDateString([], { dateStyle: 'medium' })}
                {d.size_bytes ? ` · ${kb(d.size_bytes)}` : d.url ? ` · ${linkHost(d.url)}` : ''}
              </span>
            </span>
          </a>
          <button onClick={() => onEdit(d)} aria-label={`Edit ${d.title}`}>
            Edit
          </button>
        </li>
      ))}
    </ul>
  )
}

export type DocumentEdit = { title: string; dated_at: string; note: string | null }

export function DocumentEditForm({ initial, busy, onSubmit }: { initial: Document; busy?: boolean; onSubmit: (f: DocumentEdit) => void }) {
  const [title, setTitle] = useState(initial.title)
  const [dated, setDated] = useState(initial.dated_at)
  const [note, setNote] = useState(initial.note ?? '')
  return (
    <form
      className="stack"
      onSubmit={(e) => {
        e.preventDefault()
        onSubmit({ title: title.trim(), dated_at: dated, note: note.trim() || null })
      }}
    >
      <p>
        <a href={documentHref(initial)} target="_blank" rel="noopener noreferrer">
          Open {initial.kind === 'link' ? 'link' : initial.kind === 'pdf' ? 'PDF' : 'photo'}
        </a>
      </p>
      <label>
        Title
        <input required maxLength={200} value={title} onChange={(e) => setTitle(e.target.value)} />
      </label>
      <When label="Date" value={dated} onChange={setDated} />
      <label>
        Note
        <input maxLength={1000} value={note} onChange={(e) => setNote(e.target.value)} />
      </label>
      <button type="submit" className="primary" disabled={busy || !title.trim()}>
        Save changes
      </button>
    </form>
  )
}
