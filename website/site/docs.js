(function () {
  function initDocs() {
    var searchInput = document.getElementById('docsSearch');
    var tocLinks = Array.prototype.slice.call(document.querySelectorAll('.docs-toc a'));
    var sections = Array.prototype.slice.call(document.querySelectorAll('.doc-section[id]'));
    var emptyNotice = document.getElementById('docsEmptyNotice');

    if (searchInput && sections.length) {
      searchInput.addEventListener('input', function () {
        var q = searchInput.value.trim().toLowerCase();
        var visibleCount = 0;

        sections.forEach(function (sec) {
          var hay = (sec.textContent + ' ' + (sec.getAttribute('data-keywords') || '')).toLowerCase();
          var matched = !q || hay.indexOf(q) !== -1;
          sec.classList.toggle('hidden-by-filter', !matched);
          if (matched) visibleCount += 1;

          var link = document.querySelector('.docs-toc a[href="#' + sec.id + '"]');
          if (link) {
            link.style.display = matched ? '' : 'none';
          }
        });

        if (emptyNotice) {
          emptyNotice.style.display = visibleCount === 0 ? 'block' : 'none';
        }
      });
    }

    if ('IntersectionObserver' in window && sections.length && tocLinks.length) {
      var observer = new IntersectionObserver(function (entries) {
        entries.forEach(function (entry) {
          if (!entry.isIntersecting) return;
          var id = entry.target.id;
          tocLinks.forEach(function (a) {
            a.classList.toggle('active', a.getAttribute('href') === '#' + id);
          });
        });
      }, { rootMargin: '-20% 0px -65% 0px', threshold: 0.01 });

      sections.forEach(function (sec) {
        observer.observe(sec);
      });
    }
  }

  document.addEventListener('DOMContentLoaded', initDocs);
})();
