const MAX_CLOSED_CONNS_NUM = 500

export function appendClosed(
  previous: IConnectionsItem[],
  removed: ReadonlyMap<string, IConnectionsItem>,
) {
  const overflow = previous.length + removed.size - MAX_CLOSED_CONNS_NUM
  const closed = previous.slice(Math.max(0, overflow))
  let skip = removed.size - MAX_CLOSED_CONNS_NUM
  for (const connection of removed.values()) {
    if (skip > 0) skip--
    else closed.push(connection)
  }
  return closed
}
