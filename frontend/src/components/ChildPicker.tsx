import { chooseChild, useChild } from '../child'

/** Names at the top of every page once there's more than one child. */
export function ChildPicker() {
  const { data, child } = useChild()
  if (!data || data.length < 2) return null
  return (
    <div className="child-picker" role="group" aria-label="Child">
      {data.map((c) => (
        <button key={c.id} type="button" className={c.id === child?.id ? 'chip on' : 'chip'} aria-pressed={c.id === child?.id} onClick={() => chooseChild(c.id)}>
          {c.name}
        </button>
      ))}
    </div>
  )
}
