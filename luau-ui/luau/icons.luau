export type Icon = typeof(newproxy())
type IconSet = { read [string]: Icon }

local icons: { read tabler: IconSet, read lightforest: IconSet } = ...
return icons
