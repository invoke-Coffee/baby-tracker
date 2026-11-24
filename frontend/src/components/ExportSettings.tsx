import { useChild } from '../child'

/** Download everything recorded for the child. Each export is noted in the audit log. */
export function ExportSettings() {
  const { child } = useChild()
  if (!child) return null
  const base = `/api/v1/children/${child.id}/export`
  return (
    <section className="card" id="export">
      <h2>Export {child.name}’s records</h2>
      <p className="muted small">
        Everything logged, deleted records left out. The spreadsheet version is a zip with one CSV file per kind of record, times in the household’s time zone. Uploaded
        files aren’t included.
      </p>
      <div className="btns">
        <a className="button" href={`${base}?format=csv`} download>
          Spreadsheet (CSV)
        </a>
        <a className="button" href={`${base}?format=json`} download>
          JSON
        </a>
      </div>
    </section>
  )
}
