def render_table(groups):
    width = max(len(group.name) for group in groups)
    return "\n".join(f"{group.name:<{width}}  {group.count:>5}  {group.total:>12}" for group in groups)
