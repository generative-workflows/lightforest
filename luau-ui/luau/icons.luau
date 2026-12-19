local types = require("./ui/internal/types")

export type Icon = types.Icon
type IconSet = { read [string]: Icon }

local icons: { read tabler: IconSet, read lightforest: IconSet } = ...
return icons
