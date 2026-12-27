use super::*;

impl Rows<'_> {
    fn allowed(&self, p: &Process) -> bool {
        (!self.table.mine || p.identity.uid == self.uid)
            && (!self.table.hide_kernel || !p.identity.kernel)
    }
    pub(super) fn matching(&self, q: &[String]) -> Vec<usize> {
        self.tasks
            .iter()
            .enumerate()
            .filter(|(_, p)| self.allowed(p) && task_matches(p, q))
            .map(|(i, _)| i)
            .collect()
    }
    fn ancestors(&self, matching: Vec<usize>, by_pid: &HashMap<u32, usize>) -> HashSet<usize> {
        let mut shown = HashSet::new();
        for mut i in matching {
            while shown.insert(i) {
                if !self.searching {
                    break;
                }
                let Some(&j) = by_pid.get(&self.tasks[i].parent) else {
                    break;
                };

                if !self.allowed(&self.tasks[j]) {
                    break;
                }
                i = j;
            }
        }

        shown
    }
    pub(super) fn tree(&self, matching: Vec<usize>, rows: &mut Vec<TaskRow>) {
        let tasks = self.tasks;
        let by_pid: HashMap<_, _> = tasks
            .iter()
            .enumerate()
            .map(|(i, p)| (p.key.pid, i))
            .collect();

        let shown = self.ancestors(matching, &by_pid);
        let mut children = HashMap::<usize, Vec<usize>>::new();
        let mut roots = Vec::new();
        for &i in &shown {
            if let Some(&j) = by_pid.get(&tasks[i].parent)
                && i != j
                && shown.contains(&j)
                && tasks[j].key.start <= tasks[i].key.start
            {
                children.entry(j).or_default().push(i);
            } else {
                roots.push(i);
            }
        }
        let sorted = |v: &mut Vec<usize>| {
            v.sort_unstable_by(|&a, &b| self.order(&self.row(b), &self.row(a)))
        };
        sorted(&mut roots);
        for list in children.values_mut() {
            sorted(list);
        }

        self.flatten(roots, children, rows);
    }

    fn flatten(
        &self,
        roots: Vec<usize>,
        children: HashMap<usize, Vec<usize>>,
        rows: &mut Vec<TaskRow>,
    ) {
        let mut stack: Vec<_> = roots.into_iter().map(|i| (i, 0)).collect();
        let mut visited = HashSet::new();
        while let Some((i, depth)) = stack.pop() {
            if !visited.insert(i) {
                continue;
            }
            let mut r = TaskRow {
                depth,
                ..self.row(i)
            };
            if let Some(list) = children.get(&i) {
                let branch = Group::Branch(self.tasks[i].key);
                r.expanded = self.searching || self.table.open.contains(&branch);
                if r.expanded {
                    stack.extend(list.iter().map(|&j| (j, depth + 1)));
                }
                r.group = Some(branch);
            }
            rows.push(r);
        }
    }
}
